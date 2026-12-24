//! Controllers in the stream's menu. While it is open they move through its
//! entries, and the host sees them connected and at rest.
use std::time::{Duration, Instant};

use hestia_core::stream::InputEvent;
use hestia_core::stream::input::{GamepadState, buttons};

use crate::gamepad::MAX_CONTROLLERS;
use crate::navigation::{MenuInput, Navigation};

/// How often a held direction is looked at.
pub(crate) const INTERVAL: Duration = Duration::from_millis(20);

/// What the menu answers to. The app's other menu buttons do nothing here.
const BUTTONS: u32 = buttons::UP | buttons::DOWN | buttons::LEFT | buttons::RIGHT | buttons::A | buttons::B;

#[derive(Default)]
struct Pad {
    /// As the controller last reported it, menu or not.
    state: GamepadState,
    input: MenuInput,
}

impl Pad {
    fn connected(&self) -> bool {
        self.state.active_mask & (1 << self.state.index) != 0
    }

    fn at_rest(&self) -> InputEvent {
        InputEvent::Gamepad(GamepadState {
            index: self.state.index,
            active_mask: self.state.active_mask,
            ..Default::default()
        })
    }
}

#[derive(Default)]
pub(crate) struct PadMenu {
    open: bool,
    pending: bool,
    pads: [Pad; MAX_CONTROLLERS],
}

impl PadMenu {
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Notes what a controller reports. Returns the buttons it just pressed
    /// and whether controllers came or went.
    pub fn note(&mut self, state: GamepadState) -> (u32, bool) {
        let pad = &mut self.pads[usize::from(state.index)];
        let before = std::mem::replace(&mut pad.state, state);
        for (index, pad) in self.pads.iter_mut().enumerate() {
            pad.state.index = index as u8;
            pad.state.active_mask = state.active_mask;
        }
        (state.buttons & !before.buttons, state.active_mask != before.active_mask)
    }

    /// The menu opened: lets go of what the controllers hold on the host.
    pub fn open(&mut self, mut send: impl FnMut(InputEvent)) {
        if std::mem::replace(&mut self.open, true) {
            return;
        }
        for pad in self.pads.iter_mut().filter(|pad| pad.connected()) {
            pad.input = MenuInput::already_held(pad.state.buttons, pad.state.left_stick);
            send(pad.at_rest());
        }
    }

    /// The menu closed: how the controllers are now, for the host.
    pub fn close(&mut self) -> Vec<GamepadState> {
        if !std::mem::replace(&mut self.open, false) {
            return Vec::new();
        }
        self.pads
            .iter()
            .filter(|pad| pad.connected())
            .map(|pad| pad.state)
            .collect()
    }

    /// A controller's report while the menu is open: the button the menu
    /// gets, if any.
    pub fn route(&mut self, state: GamepadState, now: Instant, mut send: impl FnMut(InputEvent)) -> Option<u32> {
        let (pressed, changed) = self.note(state);
        let pad = &mut self.pads[usize::from(state.index)];
        // The host still follows which controllers there are.
        if changed {
            send(pad.at_rest());
        }
        if !pad.connected() {
            pad.input = MenuInput::default();
            return None;
        }
        match pad
            .input
            .update(state.buttons, pressed & BUTTONS, state.left_stick, false, now)
        {
            Some(Navigation::Press(button)) => Some(button),
            _ => None,
        }
    }

    /// Return true when the caller needs to schedule a [`PadMenu::tick`].
    pub fn schedule(&mut self) -> bool {
        let wanted = self.open && !self.pending && self.pads.iter().any(|pad| pad.input.waiting());
        self.pending |= wanted;
        wanted
    }

    /// The directions held long enough to repeat.
    pub fn tick(&mut self, now: Instant) -> Vec<u32> {
        self.pending = false;
        if !self.open {
            return Vec::new();
        }
        self.pads
            .iter_mut()
            .filter_map(|pad| match pad.input.tick(now) {
                Some(Navigation::Repeat(button)) => Some(button),
                _ => None,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(index: u8, active_mask: u16, buttons: u32) -> GamepadState {
        GamepadState {
            index,
            active_mask,
            buttons,
            left_trigger: 200,
            ..Default::default()
        }
    }

    fn at_rest(index: u8, active_mask: u16) -> InputEvent {
        InputEvent::Gamepad(GamepadState {
            index,
            active_mask,
            ..Default::default()
        })
    }

    #[test]
    fn the_host_sees_every_controller_at_rest_until_the_menu_closes() {
        let mut menu = PadMenu::default();
        let now = Instant::now();
        menu.note(pad(0, 1, buttons::A));
        menu.note(pad(1, 3, buttons::X));
        assert!(menu.close().is_empty(), "it was not open");

        let mut sent = Vec::new();
        menu.open(|event| sent.push(event));
        assert_eq!(sent, [at_rest(0, 3), at_rest(1, 3)]);
        menu.open(|_| panic!("already open"));

        let quiet = |_| panic!("the host hears nothing");
        assert_eq!(
            menu.route(pad(0, 3, buttons::A), now, quiet),
            None,
            "held since the game"
        );
        assert_eq!(menu.route(pad(0, 3, 0), now, quiet), None);
        assert_eq!(menu.route(pad(0, 3, buttons::A), now, quiet), Some(buttons::A));
        for other in [buttons::X, buttons::Y, buttons::LB, buttons::PLAY] {
            assert_eq!(menu.route(pad(0, 3, other), now, quiet), None);
        }

        // One leaves and another arrives.
        let mut sent = Vec::new();
        assert_eq!(menu.route(pad(1, 1, 0), now, |event| sent.push(event)), None);
        assert_eq!(menu.route(pad(2, 5, 0), now, |event| sent.push(event)), None);
        assert_eq!(sent, [at_rest(1, 1), at_rest(2, 5)]);

        let back = menu.close();
        assert_eq!(back, [pad(0, 5, buttons::PLAY), pad(2, 5, 0)]);
    }

    #[test]
    fn a_direction_steps_once_and_then_repeats_until_let_go() {
        let mut menu = PadMenu::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        // Walking down in the game when the menu opens.
        let mut walking = pad(0, 1, 0);
        walking.left_stick = (0, i16::MIN);
        menu.note(walking);
        menu.open(|_| {});
        assert_eq!(menu.route(walking, at(0), |_| {}), None);
        assert!(!menu.schedule());

        assert_eq!(menu.route(pad(0, 1, 0), at(10), |_| {}), None);
        assert_eq!(menu.route(walking, at(20), |_| {}), Some(buttons::DOWN));
        assert!(menu.schedule());
        assert!(!menu.schedule(), "one timer at a time");
        assert!(menu.tick(at(100)).is_empty());
        assert!(menu.schedule());
        assert_eq!(menu.tick(at(400)), [buttons::DOWN]);
        assert_eq!(menu.route(pad(0, 1, 0), at(410), |_| {}), None);
        assert!(!menu.schedule());
        assert!(menu.tick(at(900)).is_empty());
    }
}
