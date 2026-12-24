//! Configurable local stream shortcuts. These are device preferences, not
//! sent to Hermes and not stored in a host's stream profile.

use serde::{Deserialize, Serialize};

use crate::stream::input::{Modifiers, buttons, vk};

/// The function keys a shortcut can use, F1 to F24.
const FUNCTION_KEYS: std::ops::RangeInclusive<u16> = vk::F1..=vk::F1 + 23;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    Disconnect,
    Stats,
    MouseCapture,
    /// Opens the stream menu, which has the keyboard and mouse while open.
    Menu,
}

impl ShortcutAction {
    /// Every action, in the order the settings page lists them.
    pub const ALL: [Self; 4] = [Self::Disconnect, Self::Stats, Self::MouseCapture, Self::Menu];

    /// By its place in [`ShortcutAction::ALL`].
    pub fn from_index(index: i32) -> Option<Self> {
        usize::try_from(index).ok().and_then(|i| Self::ALL.get(i).copied())
    }
}

/// Key code plus the required modifiers. Supports A-Z, 0-9, and F1-F24; a
/// letter or digit is the one printed on the key ([`Shortcuts::action_for`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShortcutBinding {
    pub key: u16,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub meta: bool,
}

impl ShortcutBinding {
    const fn default_for(key: u16) -> Self {
        Self {
            key,
            ctrl: true,
            alt: true,
            shift: true,
            meta: false,
        }
    }

    pub fn matches(self, key: u16, mods: Modifiers) -> bool {
        self.key == key
            && self.ctrl == mods.ctrl
            && self.alt == mods.alt
            && self.shift == mods.shift
            && self.meta == mods.meta
    }

    /// Human-readable and stable across keyboard layouts.
    pub fn label(self) -> String {
        let modifiers = [
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
            (self.meta, "Meta"),
        ];
        let mut parts: Vec<String> = modifiers
            .into_iter()
            .filter(|(held, _)| *held)
            .map(|(_, name)| name.to_owned())
            .collect();
        parts.push(if FUNCTION_KEYS.contains(&self.key) {
            format!("F{}", self.key - vk::F1 + 1)
        } else if let Some(c) = u8::try_from(self.key).ok().filter(u8::is_ascii_alphanumeric) {
            char::from(c).to_string()
        } else {
            format!("0x{:X}", self.key)
        });
        parts.join("+")
    }

    /// Reads a shortcut as [`ShortcutBinding::label`] writes it (any case,
    /// spaces allowed): modifiers and one key, `Ctrl+Alt+Shift+Q`, `F9`.
    pub fn parse(text: &str) -> Result<Self, &'static str> {
        let mut binding = Self {
            key: 0,
            ctrl: false,
            alt: false,
            shift: false,
            meta: false,
        };
        let mut key = None;
        for token in text.split('+') {
            let name = token.trim().to_ascii_uppercase();
            let modifier = match name.as_str() {
                "CTRL" | "CONTROL" => Some(&mut binding.ctrl),
                "ALT" => Some(&mut binding.alt),
                "SHIFT" => Some(&mut binding.shift),
                "META" | "SUPER" | "WIN" => Some(&mut binding.meta),
                _ => None,
            };
            if let Some(held) = modifier {
                if *held {
                    return Err("each modifier can appear only once");
                }
                *held = true;
                continue;
            }
            if key.is_some() {
                return Err("a shortcut has only one key");
            }
            key = Some(match name.as_bytes() {
                [c] if c.is_ascii_alphanumeric() => u16::from(*c),
                _ => name
                    .strip_prefix('F')
                    .and_then(|n| n.parse::<u16>().ok())
                    .filter(|n| (1..=24).contains(n))
                    .map(|n| vk::F1 + n - 1)
                    .ok_or("use A-Z, 0-9 or F1-F24 with modifiers")?,
            });
        }
        binding.key = key.ok_or("a shortcut needs a key")?;
        // Shift alone would take capitals and symbols from what is typed.
        if !FUNCTION_KEYS.contains(&binding.key) && !(binding.ctrl || binding.alt || binding.meta) {
            return Err("letters and digits need Ctrl, Alt or Meta");
        }
        Ok(binding)
    }
}

/// The controller mouse belongs to the pad that invoked it. Keep it out of
/// the keyboard bindings and list desktop-only capture last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GamepadAction {
    Shortcut(ShortcutAction),
    ControllerMouse,
}

impl GamepadAction {
    pub const ALL: [Self; 5] = [
        Self::Shortcut(ShortcutAction::Disconnect),
        Self::Shortcut(ShortcutAction::Stats),
        Self::ControllerMouse,
        Self::Shortcut(ShortcutAction::Menu),
        Self::Shortcut(ShortcutAction::MouseCapture),
    ];

    pub fn from_index(index: i32) -> Option<Self> {
        usize::try_from(index).ok().and_then(|i| Self::ALL.get(i).copied())
    }
}

/// GameStream button masks. Zero leaves the action unbound. Triggers
/// travel as axes, so their two high bits are local to the shortcut editor.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GamepadShortcuts {
    disconnect: u32,
    stats: u32,
    mouse_capture: u32,
    controller_mouse: u32,
    menu: u32,
}

impl GamepadShortcuts {
    pub const LT: u32 = 1 << 30;
    pub const RT: u32 = 1 << 31;

    fn get(self, action: GamepadAction) -> u32 {
        match action {
            GamepadAction::Shortcut(ShortcutAction::Disconnect) => self.disconnect,
            GamepadAction::Shortcut(ShortcutAction::Stats) => self.stats,
            GamepadAction::Shortcut(ShortcutAction::MouseCapture) => self.mouse_capture,
            GamepadAction::Shortcut(ShortcutAction::Menu) => self.menu,
            GamepadAction::ControllerMouse => self.controller_mouse,
        }
    }

    pub fn label(self, action: GamepadAction) -> String {
        let mask = self.get(action);
        [
            (buttons::BACK, "Back"),
            (buttons::PLAY, "Start"),
            (buttons::SPECIAL, "Guide"),
            (buttons::LB, "LB"),
            (buttons::RB, "RB"),
            (Self::LT, "LT"),
            (Self::RT, "RT"),
            (buttons::LS_CLICK, "L3"),
            (buttons::RS_CLICK, "R3"),
            (buttons::UP, "Up"),
            (buttons::DOWN, "Down"),
            (buttons::LEFT, "Left"),
            (buttons::RIGHT, "Right"),
            (buttons::A, "A"),
            (buttons::B, "B"),
            (buttons::X, "X"),
            (buttons::Y, "Y"),
            (buttons::MISC, "Misc"),
        ]
        .into_iter()
        .filter_map(|(bit, name)| (mask & bit != 0).then_some(name))
        .collect::<Vec<_>>()
        .join("+")
    }

    pub fn action(self, mask: u32) -> Option<GamepadAction> {
        if mask.count_ones() < 2 {
            return None;
        }
        GamepadAction::ALL.into_iter().find(|&action| self.get(action) == mask)
    }

    pub fn assign(&mut self, action: GamepadAction, mask: u32) -> Result<(), &'static str> {
        if mask != 0 {
            if mask.count_ones() < 2 {
                return Err("hold at least two controller buttons together");
            }
            // A shorter combination could fire while pressing a longer one.
            for other in GamepadAction::ALL {
                let used = self.get(other);
                if other != action && used != 0 && (used & mask == used || used & mask == mask) {
                    return Err("that combination overlaps another controller shortcut");
                }
            }
        }
        match action {
            GamepadAction::Shortcut(ShortcutAction::Disconnect) => self.disconnect = mask,
            GamepadAction::Shortcut(ShortcutAction::Stats) => self.stats = mask,
            GamepadAction::Shortcut(ShortcutAction::MouseCapture) => self.mouse_capture = mask,
            GamepadAction::Shortcut(ShortcutAction::Menu) => self.menu = mask,
            GamepadAction::ControllerMouse => self.controller_mouse = mask,
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shortcuts {
    pub disconnect: ShortcutBinding,
    pub stats: ShortcutBinding,
    pub mouse_capture: ShortcutBinding,
    pub menu: ShortcutBinding,
    pub gamepad: GamepadShortcuts,
}

impl Default for Shortcuts {
    fn default() -> Self {
        Self {
            disconnect: ShortcutBinding::default_for(u16::from(b'Q')),
            stats: ShortcutBinding::default_for(u16::from(b'S')),
            mouse_capture: ShortcutBinding::default_for(u16::from(b'Z')),
            menu: ShortcutBinding::default_for(u16::from(b'M')),
            gamepad: GamepadShortcuts::default(),
        }
    }
}

impl Shortcuts {
    /// The shortcut for `action`.
    pub fn get(&self, action: ShortcutAction) -> ShortcutBinding {
        match action {
            ShortcutAction::Disconnect => self.disconnect,
            ShortcutAction::Stats => self.stats,
            ShortcutAction::MouseCapture => self.mouse_capture,
            ShortcutAction::Menu => self.menu,
        }
    }

    fn slot(&mut self, action: ShortcutAction) -> &mut ShortcutBinding {
        match action {
            ShortcutAction::Disconnect => &mut self.disconnect,
            ShortcutAction::Stats => &mut self.stats,
            ShortcutAction::MouseCapture => &mut self.mouse_capture,
            ShortcutAction::Menu => &mut self.menu,
        }
    }

    /// The action `key` runs with `mods` held, if any.
    pub fn action(&self, key: u16, mods: Modifiers) -> Option<ShortcutAction> {
        ShortcutAction::ALL
            .into_iter()
            .find(|&action| self.get(action).matches(key, mods))
    }

    /// Like [`Shortcuts::action`], for a physical key. Shortcuts are shown and
    /// typed as letters, so the letter or digit the layout has on the key
    /// (`printed`) decides; its position on a US keyboard (`key`) only where
    /// there is none: other scripts, function keys, or an unknown layout.
    pub fn action_for(&self, key: u16, printed: Option<char>, mods: Modifiers) -> Option<ShortcutAction> {
        let printed = printed
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_uppercase() as u16);
        self.action(printed.unwrap_or(key), mods)
    }

    /// Sets `action`'s shortcut. A shortcut is never allowed to shadow a
    /// different Hestia command.
    pub fn assign(&mut self, action: ShortcutAction, binding: ShortcutBinding) -> Result<(), &'static str> {
        if ShortcutAction::ALL
            .into_iter()
            .any(|other| other != action && self.get(other) == binding)
        {
            return Err("another Hestia action already uses that shortcut");
        }
        *self.slot(action) = binding;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gamepad_shortcuts_are_optional_and_independent_of_keyboard_bindings() {
        use GamepadAction::{ControllerMouse, Shortcut};
        use ShortcutAction::*;
        let mut keys: Shortcuts =
            serde_json::from_str(r#"{"stats":{"key":120,"ctrl":false,"alt":false,"shift":false,"meta":false}}"#)
                .unwrap();
        assert_eq!(keys.gamepad, GamepadShortcuts::default());
        assert_eq!(keys.gamepad.action(0), None);
        let combo = buttons::BACK | buttons::X;
        assert!(keys.gamepad.assign(Shortcut(Disconnect), buttons::X).is_err());
        keys.gamepad.assign(Shortcut(Stats), combo).unwrap();
        assert_eq!(keys.gamepad.label(Shortcut(Stats)), "Back+X");
        assert_eq!(keys.gamepad.action(combo), Some(Shortcut(Stats)));
        assert_eq!(keys.gamepad.action(combo | buttons::A), None);
        assert!(keys.gamepad.assign(Shortcut(Disconnect), combo).is_err());
        assert!(keys.gamepad.assign(Shortcut(Disconnect), combo | buttons::A).is_err());
        keys.gamepad
            .assign(Shortcut(Disconnect), buttons::BACK | buttons::Y)
            .unwrap();
        keys.gamepad
            .assign(Shortcut(MouseCapture), GamepadShortcuts::LT | buttons::X)
            .unwrap();
        assert!(keys.gamepad.assign(ControllerMouse, combo).is_err());
        keys.gamepad
            .assign(ControllerMouse, buttons::BACK | buttons::RS_CLICK)
            .unwrap();
        assert_eq!(keys.gamepad.label(ControllerMouse), "Back+R3");
        keys.gamepad
            .assign(Shortcut(Menu), buttons::BACK | buttons::PLAY)
            .unwrap();
        assert_eq!(keys.gamepad.action(buttons::BACK | buttons::PLAY), Some(Shortcut(Menu)));
        assert_eq!(keys.stats.label(), "F9");
        assert_eq!(
            serde_json::from_str::<Shortcuts>(&serde_json::to_string(&keys).unwrap()).unwrap(),
            keys
        );
        keys.gamepad.assign(Shortcut(Stats), 0).unwrap();
        assert_eq!(keys.gamepad.action(combo), None);
        assert!(keys.gamepad.label(Shortcut(Stats)).is_empty());
    }

    #[test]
    fn parses_and_formats_shortcuts() {
        let expected = Shortcuts::default().disconnect;
        assert_eq!(ShortcutBinding::parse("ctrl + alt+ shift +q"), Ok(expected));
        assert_eq!(expected.label(), "Ctrl+Alt+Shift+Q");
        assert_eq!(ShortcutBinding::parse("Ctrl+F12").unwrap().label(), "Ctrl+F12");
        assert_eq!(ShortcutBinding::parse("F24").unwrap().label(), "F24");
        assert_eq!(ShortcutBinding::parse("Meta+f").unwrap().label(), "Meta+F");
        assert_eq!(ShortcutBinding::parse("Alt+7").unwrap().label(), "Alt+7");
        assert!(ShortcutBinding::parse("X").is_err());
        assert!(ShortcutBinding::parse("Shift+X").is_err());
        assert!(ShortcutBinding::parse("Ctrl+Shift").is_err());
        assert!(ShortcutBinding::parse("Ctrl+Ctrl+Q").is_err());
        assert!(ShortcutBinding::parse("Ctrl+Q+W").is_err());
        assert!(ShortcutBinding::parse("Ctrl+F25").is_err());
        assert!(ShortcutBinding::parse("Ctrl+").is_err());
        assert!(ShortcutBinding::parse("").is_err());
    }

    #[test]
    fn shortcuts_go_by_the_printed_letter() {
        let keys = Shortcuts::default();
        let all = Modifiers {
            ctrl: true,
            alt: true,
            shift: true,
            meta: false,
        };
        let us = |c: char| c as u16;
        // French: M is right of L (US ;), A and Q trade places.
        let semicolon = 0xBA;
        assert_eq!(keys.action_for(semicolon, Some('m'), all), Some(ShortcutAction::Menu));
        assert_eq!(keys.action_for(us('M'), Some(','), all), Some(ShortcutAction::Menu));
        assert_eq!(
            keys.action_for(us('A'), Some('q'), all),
            Some(ShortcutAction::Disconnect)
        );
        assert_eq!(keys.action_for(us('Q'), Some('a'), all), None);
        // Cyrillic, or a layout nobody reported: by position.
        assert_eq!(keys.action_for(us('M'), Some('ь'), all), Some(ShortcutAction::Menu));
        assert_eq!(keys.action_for(us('M'), None, all), Some(ShortcutAction::Menu));
        assert_eq!(keys.action_for(us('M'), Some('m'), Modifiers::default()), None);
    }

    #[test]
    fn labels_parse_back() {
        for action in ShortcutAction::ALL {
            let binding = Shortcuts::default().get(action);
            assert_eq!(ShortcutBinding::parse(&binding.label()), Ok(binding));
        }
    }

    #[test]
    fn actions_by_index() {
        assert_eq!(ShortcutAction::from_index(0), Some(ShortcutAction::Disconnect));
        assert_eq!(ShortcutAction::from_index(2), Some(ShortcutAction::MouseCapture));
        assert_eq!(ShortcutAction::from_index(3), Some(ShortcutAction::Menu));
        assert_eq!(ShortcutAction::from_index(4), None);
        assert_eq!(ShortcutAction::from_index(-1), None);
    }

    #[test]
    fn no_duplicate_commands() {
        let mut keys = Shortcuts::default();
        assert!(keys.assign(ShortcutAction::Disconnect, keys.stats).is_err());
        assert_eq!(keys.disconnect.label(), "Ctrl+Alt+Shift+Q");
        // Its own shortcut again is fine.
        keys.assign(ShortcutAction::Stats, keys.stats).unwrap();
        keys.assign(ShortcutAction::Disconnect, ShortcutBinding::parse("Ctrl+F9").unwrap())
            .unwrap();
        assert_eq!(
            keys.action(
                u16::from(b'Q'),
                Modifiers {
                    ctrl: true,
                    alt: true,
                    shift: true,
                    meta: false
                }
            ),
            None
        );
        assert_eq!(
            keys.action(
                vk::F1 + 8,
                Modifiers {
                    ctrl: true,
                    ..Modifiers::default()
                }
            ),
            Some(ShortcutAction::Disconnect)
        );
    }
}
