mod locale;
mod translator;

pub use locale::Locale;
pub use translator::{ALL_KEYS, Key, prefixed_error, translate};
