//! Interface language. Each text is written in all three languages where it is used, so there is no
//! translation key that could be missing.

use crate::store::local;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Lang {
    Pt,
    #[default]
    En,
    Ja,
}

pub const LANGS: [(Lang, &str); 3] = [(Lang::En, "English"), (Lang::Pt, "Português"), (Lang::Ja, "日本語")];

static CURRENT: AtomicU8 = AtomicU8::new(Lang::En as u8);

pub fn set(l: Lang) {
    CURRENT.store(l as u8, Ordering::Relaxed);
}

pub fn lang() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        0 => Lang::Pt,
        2 => Lang::Ja,
        _ => Lang::En,
    }
}

pub fn t(pt: &'static str, en: &'static str, ja: &'static str) -> &'static str {
    match lang() {
        Lang::Pt => pt,
        Lang::En => en,
        Lang::Ja => ja,
    }
}

/// `format!` with the template chosen by the language: `tf!("pt {}", "en {}", "ja {}", value)`.
#[macro_export]
macro_rules! tf {
    ($pt:literal, $en:literal, $ja:literal $(, $a:expr)* $(,)?) => {
        match $crate::i18n::lang() {
            $crate::i18n::Lang::Pt => format!($pt $(, $a)*),
            $crate::i18n::Lang::En => format!($en $(, $a)*),
            $crate::i18n::Lang::Ja => format!($ja $(, $a)*),
        }
    };
}

pub fn date_pattern() -> &'static str {
    t("%d/%m/%Y", "%b %-d, %Y", "%Y/%m/%d")
}

pub fn day_month_pattern() -> &'static str {
    t("%d/%m", "%b %-d", "%-m/%-d")
}

pub fn date(ms: i64) -> String {
    local(ms).format(date_pattern()).to_string()
}

pub fn date_short(ms: i64) -> String {
    local(ms).format(t("%d/%m/%y", "%m/%d/%y", "%y/%m/%d")).to_string()
}

pub fn datetime(ms: i64) -> String {
    format!("{} {}", date(ms), time(ms))
}

pub fn day_time(ms: i64) -> String {
    format!("{} {}", local(ms).format(day_month_pattern()), time(ms))
}

pub fn time(ms: i64) -> String {
    local(ms).format("%H:%M").to_string()
}
