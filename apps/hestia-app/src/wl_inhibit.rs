//! What a stream asks of a Wayland compositor for the window it runs in:
//!
//! - to keep the screen on (`zwp_idle_inhibit_manager_v1`). Compositors count
//!   keyboards, mice and touch as activity but not game controllers, so the
//!   screen would lock in the middle of a game;
//! - in full screen, to hand over the key combinations it keeps for itself,
//!   such as Alt+Tab and Super (`zwp_keyboard_shortcuts_inhibit_manager_v1`).
//!   Some ask the user first, and may take them back at any time.
//!
//! Both hold for one surface, and only while it is visible or has the
//! keyboard: the compositor sees to that. winit owns the Wayland connection
//! and reads its socket; this attaches to the same display with a queue of
//! its own, as `wl_surface` does.

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::NonNull;

use log::{debug, info};
use slint::winit_030::WinitWindowAccessor;
use slint::winit_030::winit::raw_window_handle::{
    HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle,
};
use slint::winit_030::winit::window::Window;
use wayland_client::backend::{Backend, ObjectId};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, delegate_noop};
use wayland_protocols::wp::idle_inhibit::zv1::client::{
    zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1, zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1,
};
use wayland_protocols::wp::keyboard_shortcuts_inhibit::zv1::client::{
    zwp_keyboard_shortcuts_inhibit_manager_v1::ZwpKeyboardShortcutsInhibitManagerV1,
    zwp_keyboard_shortcuts_inhibitor_v1::{self, ZwpKeyboardShortcutsInhibitorV1},
};

/// What the stream wants, and what was asked for it.
#[derive(Default)]
struct Guard {
    awake: bool,
    system_keys: bool,
    fullscreen: bool,
    window: Option<WindowInhibitors>,
}

thread_local! {
    /// The window's, on the UI thread.
    static GUARD: RefCell<Guard> = RefCell::default();
}

/// Keeps the screen on (`awake`), and sends the desktop's own key
/// combinations to the window while it is in full screen (`system_keys`).
/// Call on the UI thread; nothing happens off Wayland.
pub(crate) fn set(window: &slint::Window, awake: bool, system_keys: bool) {
    GUARD.with_borrow_mut(|guard| {
        guard.awake = awake;
        guard.system_keys = system_keys;
        if awake || system_keys {
            guard.fullscreen = window
                .with_winit_window(|w: &Window| w.fullscreen().is_some())
                .unwrap_or(false);
            if guard.window.is_none() {
                guard.window = WindowInhibitors::new(window);
            }
        }
        guard.apply();
    });
}

/// The window entered or left full screen, by whatever means.
pub(crate) fn set_fullscreen(on: bool) {
    GUARD.with_borrow_mut(|guard| {
        if guard.fullscreen != on {
            guard.fullscreen = on;
            guard.apply();
        }
    });
}

/// Logs what the compositor answered since the last call: it may ask the user
/// about the key combinations, who may refuse or take them back.
pub(crate) fn log_answers() {
    GUARD.with_borrow_mut(|guard| {
        if let Some(window) = &mut guard.window {
            window.dispatch();
        }
    });
}

/// Lets go of everything. Call before the window's event loop goes away.
pub(crate) fn release() {
    GUARD.with_borrow_mut(|guard| *guard = Guard::default());
}

impl Guard {
    fn apply(&mut self) {
        let (awake, system_keys) = (self.awake, self.system_keys && self.fullscreen);
        if let Some(window) = &mut self.window {
            window.set(awake, system_keys);
        }
        if !self.awake && !self.system_keys {
            self.window = None;
        }
    }
}

/// The compositor's inhibitors for one surface.
struct WindowInhibitors {
    connection: Connection,
    queue: EventQueue<State>,
    surface: WlSurface,
    state: State,
    idle: Option<ZwpIdleInhibitorV1>,
    keys: Option<ZwpKeyboardShortcutsInhibitorV1>,
}

#[derive(Default)]
struct State {
    idle_manager: Option<ZwpIdleInhibitManagerV1>,
    keys_manager: Option<ZwpKeyboardShortcutsInhibitManagerV1>,
    seat: Option<WlSeat>,
    /// The compositor's word on the key combinations: ours, or not (yet).
    keys_active: bool,
}

impl WindowInhibitors {
    /// `None` when the window is not a Wayland one.
    fn new(window: &slint::Window) -> Option<Self> {
        let (display, surface) = window.with_winit_window(|window| {
            let display = match window.display_handle().ok()?.as_raw() {
                RawDisplayHandle::Wayland(handle) => handle.display,
                _ => return None,
            };
            let surface = match window.window_handle().ok()?.as_raw() {
                RawWindowHandle::Wayland(handle) => handle.surface,
                _ => return None,
            };
            Some((display, surface))
        })??;
        // SAFETY: winit's display, alive as long as its event loop, and the
        // window's surface. `release` runs before either goes away.
        unsafe { Self::from_raw(display, surface) }
    }

    /// # Safety
    ///
    /// `display` must be a live `wl_display` and `surface` a live
    /// `wl_surface` of it, both outliving this. The display is never closed
    /// and the surface never destroyed here.
    unsafe fn from_raw(display: NonNull<c_void>, surface: NonNull<c_void>) -> Option<Self> {
        // SAFETY: the caller's display; a foreign backend never closes it.
        let backend = unsafe { Backend::from_foreign_display(display.as_ptr().cast()) };
        let connection = Connection::from_backend(backend);
        let mut queue = connection.new_event_queue();
        // SAFETY: the caller's surface. The proxy made here is only ever
        // passed as an argument, never destroyed.
        let id = unsafe { ObjectId::from_ptr(WlSurface::interface(), surface.as_ptr().cast()) }.ok()?;
        let surface = WlSurface::from_id(&connection, id).ok()?;
        let mut state = State::default();
        connection.display().get_registry(&queue.handle(), ());
        queue.roundtrip(&mut state).ok()?;
        if state.idle_manager.is_none() {
            info!("the compositor has no idle inhibitor: the screen may turn off during a stream");
        }
        if state.keys_manager.is_none() {
            info!("the compositor keeps its key combinations (no shortcuts inhibitor)");
        }
        Some(Self {
            connection,
            queue,
            surface,
            state,
            idle: None,
            keys: None,
        })
    }

    fn set(&mut self, awake: bool, system_keys: bool) {
        let handle = self.queue.handle();
        if !awake {
            if let Some(idle) = self.idle.take() {
                idle.destroy();
                info!("the screen may turn off again");
            }
        } else if let (None, Some(manager)) = (&self.idle, &self.state.idle_manager) {
            self.idle = Some(manager.create_inhibitor(&self.surface, &handle, ()));
            info!("keeping the screen on");
        }
        if !system_keys {
            if let Some(keys) = self.keys.take() {
                keys.destroy();
                self.state.keys_active = false;
                info!("the desktop has its key combinations back");
            }
        } else if let (None, Some(manager), Some(seat)) = (&self.keys, &self.state.keys_manager, &self.state.seat) {
            self.keys = Some(manager.inhibit_shortcuts(&self.surface, seat, &handle, ()));
            info!("asked for the desktop's key combinations");
        }
        self.dispatch();
        let _ = self.connection.flush();
    }

    fn dispatch(&mut self) {
        if let Err(e) = self.queue.dispatch_pending(&mut self.state) {
            debug!("inhibitors: {e}");
        }
    }
}

impl Drop for WindowInhibitors {
    fn drop(&mut self) {
        self.set(false, false);
        if let Some(manager) = &self.state.idle_manager {
            manager.destroy();
        }
        if let Some(manager) = &self.state.keys_manager {
            manager.destroy();
        }
        let _ = self.connection.flush();
    }
}

impl Dispatch<WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        let wl_registry::Event::Global { name, interface, .. } = event else {
            return;
        };
        if interface == ZwpIdleInhibitManagerV1::interface().name && state.idle_manager.is_none() {
            state.idle_manager = Some(registry.bind(name, 1, handle, ()));
        } else if interface == ZwpKeyboardShortcutsInhibitManagerV1::interface().name && state.keys_manager.is_none() {
            state.keys_manager = Some(registry.bind(name, 1, handle, ()));
        } else if interface == WlSeat::interface().name && state.seat.is_none() {
            state.seat = Some(registry.bind(name, 1, handle, ()));
        }
    }
}

impl Dispatch<ZwpKeyboardShortcutsInhibitorV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZwpKeyboardShortcutsInhibitorV1,
        event: zwp_keyboard_shortcuts_inhibitor_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwp_keyboard_shortcuts_inhibitor_v1::Event::Active => state.keys_active = true,
            zwp_keyboard_shortcuts_inhibitor_v1::Event::Inactive => state.keys_active = false,
            _ => return,
        }
        info!(
            "the compositor {} its key combinations",
            if state.keys_active { "handed over" } else { "took back" }
        );
    }
}

delegate_noop!(State: ignore WlSeat);
delegate_noop!(State: ZwpIdleInhibitManagerV1);
delegate_noop!(State: ZwpIdleInhibitorV1);
delegate_noop!(State: ZwpKeyboardShortcutsInhibitManagerV1);

#[cfg(test)]
mod tests {
    use super::*;

    /// A compositor with one surface, in-process: it counts the inhibitors.
    mod compositor {
        use std::os::unix::net::UnixStream;
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
        use std::thread::JoinHandle;
        use std::time::Duration;

        use wayland_protocols::wp::idle_inhibit::zv1::server::{
            zwp_idle_inhibit_manager_v1::{self as idle_manager, ZwpIdleInhibitManagerV1},
            zwp_idle_inhibitor_v1::{self as idle, ZwpIdleInhibitorV1},
        };
        use wayland_protocols::wp::keyboard_shortcuts_inhibit::zv1::server::{
            zwp_keyboard_shortcuts_inhibit_manager_v1::{self as keys_manager, ZwpKeyboardShortcutsInhibitManagerV1},
            zwp_keyboard_shortcuts_inhibitor_v1::{self as keys, ZwpKeyboardShortcutsInhibitorV1},
        };
        use wayland_server::backend::ClientData;
        use wayland_server::protocol::wl_compositor::{self, WlCompositor};
        use wayland_server::protocol::wl_seat::{self, WlSeat};
        use wayland_server::protocol::wl_surface::{self, WlSurface};
        use wayland_server::{Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New};

        #[derive(Default)]
        pub struct Counts {
            pub idle: AtomicI32,
            pub keys: AtomicI32,
        }
        struct Server(Arc<Counts>);
        struct NoData;
        impl ClientData for NoData {}

        macro_rules! global {
            ($($interface:ty),*) => {$(
                impl GlobalDispatch<$interface, ()> for Server {
                    fn bind(
                        _: &mut Self,
                        _: &DisplayHandle,
                        _: &Client,
                        resource: New<$interface>,
                        _: &(),
                        data_init: &mut DataInit<'_, Self>,
                    ) {
                        data_init.init(resource, ());
                    }
                }
            )*};
        }
        global!(
            WlCompositor,
            WlSeat,
            ZwpIdleInhibitManagerV1,
            ZwpKeyboardShortcutsInhibitManagerV1
        );

        macro_rules! requests {
            ($interface:ty, $request:ty, |$server:ident, $asked:ident, $init:ident| $body:expr) => {
                impl Dispatch<$interface, ()> for Server {
                    fn request(
                        $server: &mut Self,
                        _: &Client,
                        _: &$interface,
                        $asked: $request,
                        _: &(),
                        _: &DisplayHandle,
                        $init: &mut DataInit<'_, Self>,
                    ) {
                        $body
                    }
                }
            };
        }
        requests!(WlCompositor, wl_compositor::Request, |_s, request, init| {
            if let wl_compositor::Request::CreateSurface { id } = request {
                init.init(id, ());
            }
        });
        requests!(WlSurface, wl_surface::Request, |_s, _r, _i| ());
        requests!(WlSeat, wl_seat::Request, |_s, _r, _i| ());
        requests!(
            ZwpIdleInhibitManagerV1,
            idle_manager::Request,
            |server, request, init| {
                if let idle_manager::Request::CreateInhibitor { id, .. } = request {
                    init.init(id, ());
                    server.0.idle.fetch_add(1, Ordering::SeqCst);
                }
            }
        );
        requests!(ZwpIdleInhibitorV1, idle::Request, |server, request, _i| {
            if let idle::Request::Destroy = request {
                server.0.idle.fetch_sub(1, Ordering::SeqCst);
            }
        });
        requests!(
            ZwpKeyboardShortcutsInhibitManagerV1,
            keys_manager::Request,
            |server, request, init| {
                if let keys_manager::Request::InhibitShortcuts { id, .. } = request {
                    init.init(id, ()).active();
                    server.0.keys.fetch_add(1, Ordering::SeqCst);
                }
            }
        );
        requests!(ZwpKeyboardShortcutsInhibitorV1, keys::Request, |server, request, _i| {
            if let keys::Request::Destroy = request {
                server.0.keys.fetch_sub(1, Ordering::SeqCst);
            }
        });

        /// Serves one client on `socket` until `stop`, with or without the
        /// two protocols.
        pub fn serve(
            socket: UnixStream,
            inhibitors: bool,
            counts: Arc<Counts>,
            stop: Arc<AtomicBool>,
        ) -> JoinHandle<()> {
            std::thread::spawn(move || {
                let mut display = Display::<Server>::new().unwrap();
                let mut handle = display.handle();
                handle.create_global::<Server, WlCompositor, ()>(4, ());
                handle.create_global::<Server, WlSeat, ()>(7, ());
                if inhibitors {
                    handle.create_global::<Server, ZwpIdleInhibitManagerV1, ()>(1, ());
                    handle.create_global::<Server, ZwpKeyboardShortcutsInhibitManagerV1, ()>(1, ());
                }
                handle.insert_client(socket, Arc::new(NoData)).unwrap();
                let mut server = Server(counts);
                while !stop.load(Ordering::Relaxed) {
                    display.dispatch_clients(&mut server).unwrap();
                    display.flush_clients().unwrap();
                    std::thread::sleep(Duration::from_millis(1));
                }
            })
        }
    }

    struct Client;
    impl Dispatch<WlRegistry, wayland_client::globals::GlobalListContents> for Client {
        fn event(
            _: &mut Self,
            _: &WlRegistry,
            _: wl_registry::Event,
            _: &wayland_client::globals::GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }
    delegate_noop!(Client: ignore wayland_client::protocol::wl_compositor::WlCompositor);
    delegate_noop!(Client: ignore WlSurface);

    /// Runs `body` with a guard on a fresh surface of `connection`, and a
    /// function that waits until the compositor has seen every request.
    fn with_guard(connection: &Connection, body: impl FnOnce(&mut Guard, &mut dyn FnMut())) {
        use wayland_client::protocol::wl_compositor::WlCompositor;
        let (globals, mut queue) = wayland_client::globals::registry_queue_init::<Client>(connection).unwrap();
        let compositor: WlCompositor = globals.bind(&queue.handle(), 1..=4, ()).unwrap();
        let surface = compositor.create_surface(&queue.handle(), ());
        queue.roundtrip(&mut Client).unwrap();
        let display = NonNull::new(connection.backend().display_ptr().cast::<c_void>()).unwrap();
        let pointer = NonNull::new(surface.id().as_ptr().cast::<c_void>()).unwrap();
        let mut guard = Guard {
            // SAFETY: this function's display and surface, which outlive it.
            window: unsafe { WindowInhibitors::from_raw(display, pointer) },
            ..Guard::default()
        };
        assert!(guard.window.is_some());
        body(&mut guard, &mut || {
            queue.roundtrip(&mut Client).unwrap();
        });
        drop(guard);
        queue.roundtrip(&mut Client).unwrap();
        surface.destroy();
    }

    fn against(inhibitors: bool, body: impl FnOnce(&mut Guard, &mut dyn FnMut() -> (i32, i32))) -> (i32, i32) {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        let (server, client) = std::os::unix::net::UnixStream::pair().unwrap();
        let (counts, stop) = (
            Arc::new(compositor::Counts::default()),
            Arc::new(AtomicBool::new(false)),
        );
        let thread = compositor::serve(server, inhibitors, counts.clone(), stop.clone());
        let connection = Connection::from_socket(client).unwrap();
        let read = || (counts.idle.load(Ordering::SeqCst), counts.keys.load(Ordering::SeqCst));
        with_guard(&connection, |guard, settle| {
            body(guard, &mut || {
                settle();
                read()
            })
        });
        let left = read();
        stop.store(true, Ordering::Relaxed);
        thread.join().unwrap();
        left
    }

    #[test]
    fn system_keys_need_full_screen_and_the_screen_stays_on_without_it() {
        let left = against(true, |guard, held| {
            assert_eq!(held(), (0, 0));
            // A stream in a window: only the screen.
            (guard.awake, guard.system_keys) = (true, true);
            guard.apply();
            assert_eq!(held(), (1, 0));
            guard.fullscreen = true;
            guard.apply();
            assert_eq!(held(), (1, 1));
            guard.apply();
            assert_eq!(held(), (1, 1), "asked again for nothing");
            // The menu opens, and closes.
            guard.system_keys = false;
            guard.apply();
            assert_eq!(held(), (1, 0));
            guard.system_keys = true;
            guard.apply();
            assert_eq!(held(), (1, 1));
            // Out of full screen.
            guard.fullscreen = false;
            guard.apply();
            assert_eq!(held(), (1, 0));
            // The stream ends.
            (guard.awake, guard.system_keys) = (false, false);
            guard.apply();
            assert!(guard.window.is_none());
            assert_eq!(held(), (0, 0));
        });
        assert_eq!(left, (0, 0));
    }

    #[test]
    fn a_dropped_guard_lets_go_of_everything() {
        let left = against(true, |guard, held| {
            (guard.awake, guard.system_keys, guard.fullscreen) = (true, true, true);
            guard.apply();
            assert_eq!(held(), (1, 1));
        });
        assert_eq!(left, (0, 0));
    }

    #[test]
    fn a_compositor_without_the_protocols_is_left_alone() {
        against(false, |guard, held| {
            (guard.awake, guard.system_keys, guard.fullscreen) = (true, true, true);
            guard.apply();
            assert_eq!(held(), (0, 0));
        });
    }
}
