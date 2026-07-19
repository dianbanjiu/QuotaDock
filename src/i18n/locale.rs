use serde::{Deserialize, Deserializer, Serialize};

/// Locale codes persisted in configuration and shared by UI and notifications.
#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq, Eq)]
pub enum Locale {
    #[serde(rename = "zh-CN")]
    #[default]
    ZhCn,
    #[serde(rename = "zh-TW")]
    ZhTw,
    #[serde(rename = "en")]
    En,
}

impl Locale {
    pub const SUPPORTED: [Self; 3] = [Self::ZhCn, Self::ZhTw, Self::En];

    pub const fn code(self) -> &'static str {
        match self {
            Self::ZhCn => "zh-CN",
            Self::ZhTw => "zh-TW",
            Self::En => "en",
        }
    }

    /// Unsupported codes use English so a future or manually edited config stays usable.
    pub fn from_code(code: &str) -> Self {
        match code {
            "zh-CN" | "zh-Hans" => Self::ZhCn,
            "zh-TW" | "zh-Hant" => Self::ZhTw,
            "en" | "en-US" | "en-GB" => Self::En,
            _ => Self::En,
        }
    }
}

impl<'de> Deserialize<'de> for Locale {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let code = String::deserialize(deserializer)?;
        Ok(Self::from_code(&code))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_codes_and_falls_back_for_unsupported_locales() {
        assert_eq!(serde_json::to_string(&Locale::ZhTw).unwrap(), "\"zh-TW\"");
        assert_eq!(Locale::from_code("fr"), Locale::En);
        assert_eq!(
            serde_json::from_str::<Locale>("\"future\"").unwrap(),
            Locale::En
        );
        assert_eq!(Locale::default(), Locale::ZhCn);
    }
}
