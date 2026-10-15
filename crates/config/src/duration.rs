//! Human-readable durations such as `500ms`, `30s`, `5m`, `2h` or `14d`.

use std::fmt;
use std::str::FromStr;
use std::time::Duration;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A duration written with one unit suffix: `ms`, `s`, `m`, `h` or `d`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Dur(pub Duration);

impl Dur {
    pub const fn millis(ms: u64) -> Self {
        Self(Duration::from_millis(ms))
    }

    pub const fn secs(s: u64) -> Self {
        Self(Duration::from_secs(s))
    }

    pub const fn get(self) -> Duration {
        self.0
    }
}

/// Error for an unparsable duration.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid duration {0:?}: use a number with ms, s, m, h or d, e.g. \"30s\"")]
pub struct DurError(String);

impl FromStr for Dur {
    type Err = DurError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let t = s.trim();
        let split = t
            .find(|c: char| !c.is_ascii_digit())
            .ok_or_else(|| DurError(s.to_owned()))?;
        let (num, unit) = t.split_at(split);
        let n: u64 = num.parse().map_err(|_| DurError(s.to_owned()))?;
        let ms_per_unit: u64 = match unit.trim() {
            "ms" => 1,
            "s" => 1_000,
            "m" | "min" => 60_000,
            "h" => 3_600_000,
            "d" => 86_400_000,
            _ => return Err(DurError(s.to_owned())),
        };
        let ms = n
            .checked_mul(ms_per_unit)
            .ok_or_else(|| DurError(s.to_owned()))?;
        Ok(Self(Duration::from_millis(ms)))
    }
}

impl fmt::Display for Dur {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ms = self.0.as_millis();
        for (unit, size) in [
            ("d", 86_400_000u128),
            ("h", 3_600_000),
            ("m", 60_000),
            ("s", 1_000),
        ] {
            if ms != 0 && ms.is_multiple_of(size) {
                return write!(f, "{}{unit}", ms / size);
            }
        }
        write!(f, "{ms}ms")
    }
}

impl Serialize for Dur {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Dur {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

impl JsonSchema for Dur {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Duration".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "pattern": "^\\s*[0-9]+\\s*(ms|s|m|min|h|d)\\s*$",
            "description": "A duration with one unit: ms, s, m, h or d, e.g. \"30s\" or \"5m\".",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn parses_units() {
        assert_eq!("500ms".parse::<Dur>().unwrap(), Dur::millis(500));
        assert_eq!("30s".parse::<Dur>().unwrap(), Dur::secs(30));
        assert_eq!(" 5 m ".parse::<Dur>().unwrap(), Dur::secs(300));
        assert_eq!("2h".parse::<Dur>().unwrap(), Dur::secs(7200));
        assert_eq!("14d".parse::<Dur>().unwrap(), Dur::secs(14 * 86_400));
    }

    #[test]
    fn rejects_garbage() {
        for bad in ["", "s", "10", "1.5s", "-1s", "10x", "99999999999999999999d"] {
            assert!(bad.parse::<Dur>().is_err(), "{bad:?} should fail");
        }
    }

    #[test]
    fn displays_largest_unit() {
        assert_eq!(Dur::millis(1500).to_string(), "1500ms");
        assert_eq!(Dur::secs(60).to_string(), "1m");
        assert_eq!(Dur::secs(86_400 * 2).to_string(), "2d");
        assert_eq!(Dur::millis(0).to_string(), "0ms");
    }

    proptest! {
        #[test]
        fn display_round_trips(ms in 0u64..10_000_000_000) {
            let d = Dur::millis(ms);
            prop_assert_eq!(d.to_string().parse::<Dur>().unwrap(), d);
        }
    }
}
