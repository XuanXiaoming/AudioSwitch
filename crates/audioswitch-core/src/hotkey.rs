use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

impl Mods {
    pub const fn ctrl() -> Self {
        Self { ctrl: true, ..Self::new() }
    }
    pub const fn alt() -> Self {
        Self { alt: true, ..Self::new() }
    }
    pub const fn new() -> Self {
        Self { ctrl: false, alt: false, shift: false, win: false }
    }
    pub fn is_empty(&self) -> bool {
        !(self.ctrl || self.alt || self.shift || self.win)
    }
    /// Win32 MOD_* flags without MOD_NOREPEAT.
    pub fn win32_bits(&self) -> u32 {
        let mut bits = 0;
        if self.alt {
            bits |= 0x0001;
        }
        if self.ctrl {
            bits |= 0x0002;
        }
        if self.shift {
            bits |= 0x0004;
        }
        if self.win {
            bits |= 0x0008;
        }
        bits
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
    Insert,
    Delete,
    Space,
    Tab,
    Function(u8),
    /// Uppercase ASCII letter A-Z.
    Letter(u8),
    /// ASCII digit 0-9.
    Digit(u8),
}

impl Key {
    pub fn vk(&self) -> u16 {
        match *self {
            Key::Up => 0x26,
            Key::Down => 0x28,
            Key::Left => 0x25,
            Key::Right => 0x27,
            Key::PageUp => 0x21,
            Key::PageDown => 0x22,
            Key::Home => 0x24,
            Key::End => 0x23,
            Key::Insert => 0x2D,
            Key::Delete => 0x2E,
            Key::Space => 0x20,
            Key::Tab => 0x09,
            Key::Function(n) => 0x70 + (n.saturating_sub(1)) as u16,
            Key::Letter(c) => c as u16,
            Key::Digit(d) => 0x30 + d as u16,
        }
    }

    pub fn from_vk(vk: u16) -> Option<Key> {
        match vk {
            0x26 => Some(Key::Up),
            0x28 => Some(Key::Down),
            0x25 => Some(Key::Left),
            0x27 => Some(Key::Right),
            0x21 => Some(Key::PageUp),
            0x22 => Some(Key::PageDown),
            0x24 => Some(Key::Home),
            0x23 => Some(Key::End),
            0x2D => Some(Key::Insert),
            0x2E => Some(Key::Delete),
            0x20 => Some(Key::Space),
            0x09 => Some(Key::Tab),
            0x70..=0x87 => Some(Key::Function((vk - 0x70 + 1) as u8)),
            0x41..=0x5A => Some(Key::Letter(vk as u8)),
            0x30..=0x39 => Some(Key::Digit((vk - 0x30) as u8)),
            _ => None,
        }
    }

    pub fn label(&self) -> String {
        match *self {
            Key::Up => "Up".into(),
            Key::Down => "Down".into(),
            Key::Left => "Left".into(),
            Key::Right => "Right".into(),
            Key::PageUp => "PageUp".into(),
            Key::PageDown => "PageDown".into(),
            Key::Home => "Home".into(),
            Key::End => "End".into(),
            Key::Insert => "Insert".into(),
            Key::Delete => "Delete".into(),
            Key::Space => "Space".into(),
            Key::Tab => "Tab".into(),
            Key::Function(n) => format!("F{n}"),
            Key::Letter(c) => format!("{}", c as char),
            Key::Digit(d) => format!("{}", d),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KeyCombo {
    pub mods: Mods,
    pub key: Key,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseError {
    Empty,
    UnknownPart(String),
    MissingKey,
    TooManyKeys,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => write!(f, "empty hotkey"),
            ParseError::UnknownPart(p) => write!(f, "unknown key part: {p}"),
            ParseError::MissingKey => write!(f, "missing key"),
            ParseError::TooManyKeys => write!(f, "too many non-modifier keys"),
        }
    }
}

impl std::error::Error for ParseError {}

impl KeyCombo {
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        let mut mods = Mods::new();
        let mut key: Option<Key> = None;
        let mut saw_any = false;
        for raw in text.split('+') {
            let part = raw.trim();
            if part.is_empty() {
                continue;
            }
            saw_any = true;
            let lower = part.to_ascii_lowercase();
            match lower.as_str() {
                "ctrl" | "control" => mods.ctrl = true,
                "alt" => mods.alt = true,
                "shift" => mods.shift = true,
                "win" | "meta" | "super" => mods.win = true,
                _ => {
                    let parsed = parse_key(&lower).ok_or_else(|| ParseError::UnknownPart(part.to_string()))?;
                    if key.is_some() {
                        return Err(ParseError::TooManyKeys);
                    }
                    key = Some(parsed);
                }
            }
        }
        if !saw_any {
            return Err(ParseError::Empty);
        }
        let key = key.ok_or(ParseError::MissingKey)?;
        Ok(Self { mods, key })
    }

    pub fn user_valid(&self) -> bool {
        // Require a modifier unless it is a function key, to avoid stealing bare keys.
        !self.mods.is_empty() || matches!(self.key, Key::Function(_))
    }

    pub fn to_config_string(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.mods.ctrl {
            parts.push("Ctrl".into());
        }
        if self.mods.alt {
            parts.push("Alt".into());
        }
        if self.mods.shift {
            parts.push("Shift".into());
        }
        if self.mods.win {
            parts.push("Win".into());
        }
        parts.push(self.key.label());
        parts.join("+")
    }
}

fn parse_key(lower: &str) -> Option<Key> {
    let fixed = match lower {
        "up" | "arrowup" => Some(Key::Up),
        "down" | "arrowdown" => Some(Key::Down),
        "left" | "arrowleft" => Some(Key::Left),
        "right" | "arrowright" => Some(Key::Right),
        "pageup" | "pgup" => Some(Key::PageUp),
        "pagedown" | "pgdn" => Some(Key::PageDown),
        "home" => Some(Key::Home),
        "end" => Some(Key::End),
        "insert" | "ins" => Some(Key::Insert),
        "delete" | "del" => Some(Key::Delete),
        "space" => Some(Key::Space),
        "tab" => Some(Key::Tab),
        _ => None,
    };
    if fixed.is_some() {
        return fixed;
    }
    if let Some(num) = lower.strip_prefix('f') {
        if let Ok(n) = num.parse::<u8>() {
            if (1..=24).contains(&n) {
                return Some(Key::Function(n));
            }
        }
    }
    let bytes = lower.as_bytes();
    if bytes.len() == 1 {
        let b = bytes[0];
        if b.is_ascii_lowercase() {
            return Some(Key::Letter(b.to_ascii_uppercase()));
        }
        if b.is_ascii_digit() {
            return Some(Key::Digit(b - b'0'));
        }
    }
    None
}

impl fmt::Display for KeyCombo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_config_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_defaults() {
        let c = KeyCombo::parse("Ctrl+Alt+Down").unwrap();
        assert_eq!(c.mods, Mods { ctrl: true, alt: true, ..Mods::new() });
        assert_eq!(c.key, Key::Down);
        assert_eq!(c.to_config_string(), "Ctrl+Alt+Down");
        assert_eq!(c.mods.win32_bits(), 0x0002 | 0x0001);
    }

    #[test]
    fn parse_variants_case_insensitive() {
        let c = KeyCombo::parse("shift+ctrl+f12").unwrap();
        assert_eq!(c.key, Key::Function(12));
        assert_eq!(c.to_config_string(), "Ctrl+Shift+F12");
        assert!(c.user_valid());
        let c2 = KeyCombo::parse("ctrl+a").unwrap();
        assert_eq!(c2.key, Key::Letter(b'A'));
        assert_eq!(c2.key.vk(), 0x41);
        let c3 = KeyCombo::parse("alt+9").unwrap();
        assert_eq!(c3.key.vk(), 0x39);
    }

    #[test]
    fn bare_key_is_not_valid_for_users() {
        assert!(!KeyCombo::parse("Down").unwrap().user_valid());
        assert!(KeyCombo::parse("F9").unwrap().user_valid());
    }

    #[test]
    fn errors() {
        assert_eq!(KeyCombo::parse("").unwrap_err(), ParseError::Empty);
        assert_eq!(KeyCombo::parse("Ctrl+Alt").unwrap_err(), ParseError::MissingKey);
        assert_eq!(KeyCombo::parse("Ctrl+Alt+K+J").unwrap_err(), ParseError::TooManyKeys);
        assert!(matches!(KeyCombo::parse("Ctrl+Alt+Banana").unwrap_err(), ParseError::UnknownPart(_)));
    }

    #[test]
    fn vk_roundtrip() {
        for k in [Key::Up, Key::Down, Key::Left, Key::Right, Key::Function(7), Key::Letter(b'Q'), Key::Digit(3), Key::Space, Key::Tab] {
            assert_eq!(Key::from_vk(k.vk()), Some(k));
        }
        assert_eq!(Key::from_vk(0x1B), None);
    }
}
