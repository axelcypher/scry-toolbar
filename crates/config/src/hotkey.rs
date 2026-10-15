//! Global hotkeys such as `Alt+Space` or `Ctrl+Shift+K`.

use std::fmt;
use std::str::FromStr;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Modifier keys of a hotkey.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

impl Modifiers {
    pub fn any(self) -> bool {
        self.ctrl || self.alt || self.shift || self.win
    }
}

/// The non-modifier key of a hotkey.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    /// `A`–`Z`
    Letter(char),
    /// `0`–`9`
    Digit(u8),
    /// `F1`–`F24`
    Function(u8),
    Space,
    Enter,
    Tab,
    Backquote,
    Minus,
    Equal,
    Comma,
    Period,
    Slash,
    Backslash,
    Semicolon,
    Quote,
    BracketLeft,
    BracketRight,
    Insert,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    Pause,
    ScrollLock,
}

const NAMED: &[(&str, Key)] = &[
    ("Space", Key::Space),
    ("Enter", Key::Enter),
    ("Tab", Key::Tab),
    ("Backquote", Key::Backquote),
    ("Minus", Key::Minus),
    ("Equal", Key::Equal),
    ("Comma", Key::Comma),
    ("Period", Key::Period),
    ("Slash", Key::Slash),
    ("Backslash", Key::Backslash),
    ("Semicolon", Key::Semicolon),
    ("Quote", Key::Quote),
    ("BracketLeft", Key::BracketLeft),
    ("BracketRight", Key::BracketRight),
    ("Insert", Key::Insert),
    ("Delete", Key::Delete),
    ("Home", Key::Home),
    ("End", Key::End),
    ("PageUp", Key::PageUp),
    ("PageDown", Key::PageDown),
    ("Pause", Key::Pause),
    ("ScrollLock", Key::ScrollLock),
];

/// A key combination with at least one modifier (function keys may stand alone).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Hotkey {
    pub modifiers: Modifiers,
    pub key: Key,
}

impl Default for Hotkey {
    fn default() -> Self {
        Self {
            modifiers: Modifiers {
                alt: true,
                ..Modifiers::default()
            },
            key: Key::Space,
        }
    }
}

/// Error for an unparsable hotkey.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HotkeyError {
    #[error("empty hotkey")]
    Empty,
    #[error("unknown key {0:?} (examples: Space, K, F5, Backquote)")]
    UnknownKey(String),
    #[error("{0:?} is given twice")]
    Duplicate(String),
    #[error("the hotkey needs a key after the modifiers")]
    MissingKey,
    #[error("the hotkey needs a modifier (Ctrl, Alt, Shift or Win); only F1–F24 may stand alone")]
    MissingModifier,
}

impl FromStr for Hotkey {
    type Err = HotkeyError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let parts: Vec<&str> = s.split('+').map(str::trim).collect();
        if parts.iter().all(|p| p.is_empty()) {
            return Err(HotkeyError::Empty);
        }
        let mut modifiers = Modifiers::default();
        let mut key = None;
        for part in parts {
            let flag = match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => Some(&mut modifiers.ctrl),
                "alt" => Some(&mut modifiers.alt),
                "shift" => Some(&mut modifiers.shift),
                "win" | "super" | "meta" => Some(&mut modifiers.win),
                _ => None,
            };
            match flag {
                Some(flag) if *flag => return Err(HotkeyError::Duplicate(part.to_owned())),
                Some(flag) => *flag = true,
                None if key.is_some() => return Err(HotkeyError::Duplicate(part.to_owned())),
                None => key = Some(parse_key(part)?),
            }
        }
        let key = key.ok_or(HotkeyError::MissingKey)?;
        if !modifiers.any() && !matches!(key, Key::Function(_)) {
            return Err(HotkeyError::MissingModifier);
        }
        Ok(Self { modifiers, key })
    }
}

fn parse_key(s: &str) -> Result<Key, HotkeyError> {
    let unknown = || HotkeyError::UnknownKey(s.to_owned());
    if s.is_empty() {
        return Err(HotkeyError::MissingKey);
    }
    let mut chars = s.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if c.is_ascii_alphabetic() {
            return Ok(Key::Letter(c.to_ascii_uppercase()));
        }
        if let Some(d) = c.to_digit(10) {
            return Ok(Key::Digit(u8::try_from(d).map_err(|_| unknown())?));
        }
        return match c {
            '`' => Ok(Key::Backquote),
            '-' => Ok(Key::Minus),
            '=' => Ok(Key::Equal),
            ',' => Ok(Key::Comma),
            '.' => Ok(Key::Period),
            '/' => Ok(Key::Slash),
            '\\' => Ok(Key::Backslash),
            ';' => Ok(Key::Semicolon),
            '\'' => Ok(Key::Quote),
            '[' => Ok(Key::BracketLeft),
            ']' => Ok(Key::BracketRight),
            _ => Err(unknown()),
        };
    }
    if let Some(n) = s
        .strip_prefix(['F', 'f'])
        .and_then(|n| n.parse::<u8>().ok())
    {
        return if (1..=24).contains(&n) {
            Ok(Key::Function(n))
        } else {
            Err(unknown())
        };
    }
    NAMED
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(s))
        .map(|(_, k)| *k)
        .ok_or_else(unknown)
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Key::Letter(c) => write!(f, "{c}"),
            Key::Digit(d) => write!(f, "{d}"),
            Key::Function(n) => write!(f, "F{n}"),
            other => {
                let name = NAMED
                    .iter()
                    .find(|(_, k)| k == other)
                    .map_or("?", |(n, _)| n);
                f.write_str(name)
            }
        }
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let m = self.modifiers;
        for (on, name) in [
            (m.ctrl, "Ctrl"),
            (m.alt, "Alt"),
            (m.shift, "Shift"),
            (m.win, "Win"),
        ] {
            if on {
                write!(f, "{name}+")?;
            }
        }
        write!(f, "{}", self.key)
    }
}

impl Serialize for Hotkey {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Hotkey {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

impl JsonSchema for Hotkey {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Hotkey".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "description": "Modifiers and a key joined with '+', e.g. \"Alt+Space\" or \"Ctrl+Shift+K\".",
            "examples": ["Alt+Space", "Ctrl+Shift+K", "Win+Backquote", "F13"],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_hotkeys() {
        let h: Hotkey = "Alt+Space".parse().unwrap();
        assert_eq!(h, Hotkey::default());
        let h: Hotkey = "ctrl + shift + k".parse().unwrap();
        assert!(h.modifiers.ctrl && h.modifiers.shift && !h.modifiers.alt);
        assert_eq!(h.key, Key::Letter('K'));
        assert_eq!("Win+`".parse::<Hotkey>().unwrap().key, Key::Backquote);
        assert_eq!("F13".parse::<Hotkey>().unwrap().key, Key::Function(13));
    }

    #[test]
    fn rejects_bad_hotkeys() {
        assert_eq!("".parse::<Hotkey>(), Err(HotkeyError::Empty));
        assert_eq!("Alt+".parse::<Hotkey>(), Err(HotkeyError::MissingKey));
        assert_eq!("Ctrl+Alt".parse::<Hotkey>(), Err(HotkeyError::MissingKey));
        assert_eq!("K".parse::<Hotkey>(), Err(HotkeyError::MissingModifier));
        assert!(matches!(
            "Alt+Alt+K".parse::<Hotkey>(),
            Err(HotkeyError::Duplicate(_))
        ));
        assert!(matches!(
            "Alt+K+L".parse::<Hotkey>(),
            Err(HotkeyError::Duplicate(_))
        ));
        assert!(matches!(
            "Alt+F25".parse::<Hotkey>(),
            Err(HotkeyError::UnknownKey(_))
        ));
        assert!(matches!(
            "Alt+Banana".parse::<Hotkey>(),
            Err(HotkeyError::UnknownKey(_))
        ));
    }

    #[test]
    fn display_round_trips() {
        for s in [
            "Alt+Space",
            "Ctrl+Shift+K",
            "Ctrl+Alt+Shift+Win+F1",
            "Win+Backquote",
            "Alt+7",
        ] {
            let h: Hotkey = s.parse().unwrap();
            assert_eq!(h.to_string(), s);
            assert_eq!(h.to_string().parse::<Hotkey>().unwrap(), h);
        }
    }
}
