#![cfg(debug_assertions)]

use std::{cell::RefCell, rc::Rc, time::Duration};

use hestia_app::{AppWindow, MenuSound, Nav};
use i_slint_backend_testing::ElementHandle;
use slint::ComponentHandle;
use slint::platform::{Key, PointerEventButton, WindowEvent};

fn settle() {
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(400));
    slint::platform::update_timers_and_animations();
}

fn press(ui: &AppWindow, key: impl Into<slint::SharedString>) {
    let text = key.into();
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    ui.window().dispatch_event(WindowEvent::KeyReleased { text });
    settle();
}

fn window(screen: i32) -> (AppWindow, Rc<RefCell<Vec<MenuSound>>>) {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    let sounds = Rc::new(RefCell::new(Vec::new()));
    let recorded = sounds.clone();
    ui.global::<Nav>()
        .on_play_sound(move |sound| recorded.borrow_mut().push(sound));
    ui.set_starting(false);
    ui.set_screen(screen);
    ui.show().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1180.0, 760.0));
    ui.window().dispatch_event(WindowEvent::WindowActiveChanged(true));
    settle();
    (ui, sounds)
}

#[test]
fn navigation_sounds_follow_handled_actions_and_the_saved_preference() {
    let (ui, sounds) = window(3);
    ui.on_save_theme(|index, _, sounds| {
        assert!(!sounds);
        index
    });
    let tap = |label| {
        ElementHandle::find_by_accessible_label(&ui, label)
            .next()
            .unwrap()
            .mock_single_click(PointerEventButton::Left);
        settle();
    };

    assert!(sounds.borrow().is_empty());
    press(&ui, Key::DownArrow);
    press(&ui, Key::Return); // Open the theme picker.
    press(&ui, Key::Escape); // Dismiss the picker, keeping Settings open.
    assert_eq!(ui.get_screen(), 3);
    assert_eq!(
        sounds.take(),
        [MenuSound::Navigate, MenuSound::Confirm, MenuSound::Back]
    );

    press(&ui, Key::DownArrow);
    press(&ui, Key::Return); // Preview the mute switch.
    assert_eq!(sounds.take(), [MenuSound::Navigate, MenuSound::Confirm]);
    press(&ui, Key::DownArrow);
    press(&ui, Key::Escape); // Discard the change.
    assert!(sounds.borrow().is_empty());
    assert!(ui.get_saved_navigation_sounds());
    assert!(ui.global::<Nav>().get_sounds());

    // Clicking never plays a cue. Saving mute applies it to the next page.
    ui.set_screen(3);
    settle();
    tap("Navigation sounds");
    tap("Save");
    assert!(!ui.get_saved_navigation_sounds());
    press(&ui, Key::DownArrow);
    assert!(sounds.borrow().is_empty());
}

#[test]
fn typing_and_cursor_motion_are_silent_and_cancel_plays_back() {
    let (ui, sounds) = window(0);
    ui.set_add_visible(true);
    settle();
    press(&ui, "a");
    press(&ui, " ");
    press(&ui, "b");
    press(&ui, Key::LeftArrow);
    assert_eq!(ui.get_add_address(), "a b");
    assert!(sounds.borrow().is_empty());
    press(&ui, Key::DownArrow);
    press(&ui, Key::LeftArrow);
    press(&ui, Key::Return);
    assert_eq!(
        sounds.take(),
        [MenuSound::Navigate, MenuSound::Navigate, MenuSound::Back]
    );
    assert!(!ui.get_add_visible());
}

#[test]
fn stream_keys_are_silent_until_the_local_menu_opens() {
    let (ui, sounds) = window(4);
    for key in [Key::Tab, Key::DownArrow, Key::Return, Key::Escape] {
        press(&ui, key);
    }
    assert!(sounds.borrow().is_empty());
    ui.set_stream_menu_open(true);
    settle();
    press(&ui, Key::DownArrow);
    press(&ui, Key::Escape);
    assert_eq!(sounds.take(), [MenuSound::Navigate, MenuSound::Back]);
    assert!(!ui.get_stream_menu_open());
}

#[test]
fn escape_closes_a_stream_menu_nothing_was_picked_in() {
    use std::{cell::Cell, rc::Rc};
    let (ui, sounds) = window(4);
    let disconnected = Rc::new(Cell::new(0));
    let count = disconnected.clone();
    ui.on_stream_disconnect(move || count.set(count.get() + 1));
    let keys = Rc::new(Cell::new(0));
    let count = keys.clone();
    ui.on_stream_key(move |_, pressed, _, _, _, _, _| count.set(count.get() + i32::from(pressed)));

    ui.set_stream_menu_open(true);
    settle();
    press(&ui, Key::Escape);
    settle();
    assert!(!ui.get_stream_menu_open());
    assert_eq!(sounds.take(), [MenuSound::Back]);

    // Return has nothing to press yet: it shows where the focus is.
    ui.set_stream_menu_open(true);
    settle();
    press(&ui, Key::Return);
    assert!(ui.get_stream_menu_open());
    assert_eq!((disconnected.get(), keys.get()), (0, 0));
    press(&ui, Key::Return);
    assert_eq!(disconnected.get(), 1);
    assert!(!ui.get_stream_menu_open());
}
