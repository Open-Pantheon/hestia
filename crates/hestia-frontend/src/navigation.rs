//! Controller input in the menus: the app's on Linux, the stream's
//! everywhere. Never filter or repeat the state sent to a stream.
use std::time::{Duration, Instant};

use hestia_core::stream::input::buttons::*;

const DIRECTIONS: u32 = UP | DOWN | LEFT | RIGHT;
const INITIAL_DELAY: Duration = Duration::from_millis(360);
const REPEAT: Duration = Duration::from_millis(100);
// Some controllers briefly release and reassert a face button within
// a few reports. Filter contact bounce per device, only in the menus.
const BOUNCE: Duration = Duration::from_millis(25);
const HOLD_BACK: Duration = Duration::from_millis(750);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Navigation {
    Press(u32),
    Repeat(u32),
    ExitTester,
    /// Direct mode has nothing to read but Steam Input. Sent at every scan
    /// until the UI can show the offer (`desktop_pads::show_steam_offer`).
    OfferSteam,
}

#[derive(Default)]
pub(crate) struct MenuInput {
    direction: u32,
    last_action: Option<(u32, Instant)>,
    repeat: Option<Instant>,
    exit: Option<Instant>,
}

impl MenuInput {
    /// For a menu that opens under a controller in use: a direction held
    /// since before is not a step.
    pub(crate) fn already_held(buttons: u32, stick: (i16, i16)) -> Self {
        let mut input = Self::default();
        input.direction = input.direction(buttons, stick);
        input
    }

    /// Whether [`MenuInput::tick`] has something to wait for.
    pub(crate) fn waiting(&self) -> bool {
        self.exit.is_some() || self.repeat.is_some()
    }

    // Give the D-pad priority. A stick must cross the outer threshold
    // to start, then fall below the inner one to release. Keep the axis
    // through small diagonal changes instead of zigzagging down a list.
    fn direction(&self, buttons: u32, stick: (i16, i16)) -> u32 {
        let digital = buttons & DIRECTIONS;
        if digital != 0 {
            if digital & self.direction != 0 {
                return self.direction;
            }
            return digital & digital.wrapping_neg();
        }
        let (x, y) = (i32::from(stick.0), i32::from(stick.1));
        let along = match self.direction {
            UP => y,
            DOWN => -y,
            LEFT => -x,
            RIGHT => x,
            _ => 0,
        };
        let peak = x.abs().max(y.abs());
        if along >= 10500 && peak < along + 5000 {
            self.direction
        } else if peak < 18000 {
            0
        } else if x.abs() > y.abs() {
            if x > 0 { RIGHT } else { LEFT }
        } else if y > 0 {
            UP
        } else {
            DOWN
        }
    }

    pub(crate) fn update(
        &mut self,
        buttons: u32,
        pressed: u32,
        stick: (i16, i16),
        testing: bool,
        now: Instant,
    ) -> Option<Navigation> {
        let dir = self.direction(buttons, if testing { (0, 0) } else { stick });
        let changed = dir != self.direction;
        self.direction = dir;
        if !testing || buttons & B == 0 {
            self.exit = None;
        } else if pressed & B != 0 {
            self.exit = Some(now + HOLD_BACK);
        }
        if let Some(action) = [B, A, X, LB, RB].into_iter().find(|key| pressed & key != 0) {
            self.repeat = None;
            if self
                .last_action
                .is_some_and(|(last, at)| last == action && now.saturating_duration_since(at) < BOUNCE)
            {
                return None;
            }
            self.last_action = Some((action, now));
            return Some(Navigation::Press(action));
        }
        if changed {
            self.repeat = (dir != 0).then_some(now + INITIAL_DELAY);
            if dir != 0 {
                return Some(Navigation::Press(dir));
            }
        }
        None
    }

    pub(crate) fn tick(&mut self, now: Instant) -> Option<Navigation> {
        if self.exit.is_some_and(|at| now >= at) {
            self.exit = None;
            self.repeat = None;
            return Some(Navigation::ExitTester);
        }
        if self.repeat.is_some_and(|at| now >= at) {
            // No catch-up burst after a stall.
            self.repeat = Some(now + REPEAT);
            return Some(Navigation::Repeat(self.direction));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stick_ignores_drift_and_locks_one_axis_through_diagonals() {
        let mut nav = MenuInput::default();
        let mut stick = |x, y| nav.update(0, 0, (x, y), false, Instant::now());
        assert_eq!(stick(8000, -6000), None);
        assert_eq!(stick(0, i16::MIN), Some(Navigation::Press(DOWN)));
        assert_eq!(stick(22000, -21000), None);
        assert_eq!(stick(31000, -17000), Some(Navigation::Press(RIGHT)));
        assert_eq!(stick(14000, 0), None);
        assert_eq!(stick(0, 0), None);
        assert_eq!(stick(21000, 0), Some(Navigation::Press(RIGHT)));
    }

    #[test]
    fn only_directions_repeat_and_an_action_cancels_a_hold() {
        let mut nav = MenuInput::default();
        let now = Instant::now();
        assert_eq!(
            nav.update(DOWN, DOWN, (31000, 0), false, now),
            Some(Navigation::Press(DOWN))
        );
        assert_eq!(nav.tick(now + INITIAL_DELAY / 2), None);
        assert_eq!(nav.tick(now + INITIAL_DELAY), Some(Navigation::Repeat(DOWN)));
        let later = now + Duration::from_secs(2);
        assert_eq!(nav.tick(later), Some(Navigation::Repeat(DOWN)));
        assert_eq!(nav.tick(later), None);
        assert_eq!(
            nav.update(DOWN | A, A, (0, 0), false, later),
            Some(Navigation::Press(A))
        );
        assert_eq!(nav.tick(later + INITIAL_DELAY), None);
    }

    #[test]
    fn a_brief_release_does_not_confirm_or_go_back_twice() {
        for button in [A, B] {
            let mut nav = MenuInput::default();
            let now = Instant::now();
            let mut report = |down, ms| {
                let key = if down { button } else { 0 };
                nav.update(key, key, (0, 0), false, now + Duration::from_millis(ms))
            };
            assert_eq!(report(true, 0), Some(Navigation::Press(button)));
            assert_eq!(report(false, 8), None);
            assert_eq!(report(true, 12), None);
            assert_eq!(report(false, 50), None);
            assert_eq!(report(true, 90), Some(Navigation::Press(button)));
        }
    }

    #[test]
    fn tester_keeps_sticks_free_and_requires_a_continuous_hold_to_exit() {
        let mut nav = MenuInput::default();
        let now = Instant::now();
        assert_eq!(nav.update(0, 0, (32000, 0), true, now), None);
        nav.update(B, B, (0, 0), true, now);
        nav.update(0, 0, (0, 0), true, now);
        assert_eq!(nav.tick(now + HOLD_BACK), None);
        nav.update(B, B, (0, 0), true, now);
        assert_eq!(nav.tick(now + HOLD_BACK), Some(Navigation::ExitTester));
        assert_eq!(nav.tick(now + HOLD_BACK * 2), None);
    }
}
