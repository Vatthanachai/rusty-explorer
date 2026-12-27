//! UI language. The code names a text by its English (`t!("New folder")`); the table of `i18n_en::EN` pairs each Turkish text
//! with its English, and the other languages come from `locales/<code>.json` (embedded at build time, see build.rs).
//!
//! WHY the key is English but the ids are the Turkish text's: the texts were first written in Turkish, and every translation is
//! filed under the id of its Turkish text. The program finds the Turkish text of an English key (`source`) and takes the id
//! from that, so no translation had to move. A Turkish key is still understood (texts made by the shared crates, lists of
//! texts kept in the code), and an English text the table does not have is shown as it is in every language.
//!
//! `t!("New folder")` returns the string for the active language. Everything is looked up at
//! render time (nothing is cached at startup), so switching the language only needs a window
//! refresh. Strings produced on worker threads (e.g. date-group labels in a finished listing)
//! are translated again where they are drawn, via [`td`].
//!
//! A locale file maps ids to text: the id of a key is its FNV-1a 32 hash in hex
//! (`locales/_source.json` lists every key with its id; `scripts/i18n_check.py` checks files).
//! A missing text falls back to English, then to the key.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{LazyLock, OnceLock};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

include!(concat!(env!("OUT_DIR"), "/locales.rs"));

/// The language setting. `Other(i)` is `LOCALES[i]`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Lang {
    /// Follow the Windows UI language.
    #[default]
    System,
    Tr,
    En,
    Other(u16),
}

impl Lang {
    /// "system", "tr", "en" (kept as they were stored before), or a locale code ("de-DE").
    pub fn code(self) -> &'static str {
        match self {
            Lang::System => "system",
            Lang::Tr => "tr",
            Lang::En => "en",
            Lang::Other(i) => LOCALES.get(i as usize).map_or("en", |l| l.0),
        }
    }

    pub fn from_code(code: &str) -> Lang {
        match code {
            "system" => Lang::System,
            "tr" | "tr-TR" => Lang::Tr,
            "en" | "en-US" => Lang::En,
            c => LOCALES.iter().position(|l| l.0.eq_ignore_ascii_case(c)).map_or(Lang::System, |i| Lang::Other(i as u16)),
        }
    }

    /// `System` resolved to a concrete language.
    pub fn resolve(self) -> Lang {
        match self {
            Lang::System => system_lang(),
            other => other,
        }
    }

    /// The language's own name for itself ("Deutsch", "日本語").
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::System => "",
            Lang::Tr => "Türkçe",
            Lang::En => "English",
            Lang::Other(_) => {
                let code = self.code();
                NATIVE.iter().find(|n| n.0 == code).map_or(code, |n| n.1)
            }
        }
    }

    /// Every language offered: Turkish, English, then the locale files, by name.
    pub fn all() -> Vec<Lang> {
        let mut v = vec![Lang::Tr, Lang::En];
        let mut others: Vec<Lang> = (0..LOCALES.len() as u16).map(Lang::Other).collect();
        others.sort_by_key(|l| l.native_name().to_lowercase());
        v.extend(others);
        v
    }
}

impl Serialize for Lang {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.code())
    }
}

impl<'de> Deserialize<'de> for Lang {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Lang::from_code(&String::deserialize(d)?))
    }
}

/// Names in their own language, for every locale Files ships (shown when a file exists).
const NATIVE: &[(&str, &str)] = &[
    ("af", "Afrikaans"),
    ("ar", "العربية"),
    ("be-BY", "Беларуская"),
    ("bg", "Български"),
    ("ca", "Català"),
    ("cs-CZ", "Čeština"),
    ("da", "Dansk"),
    ("de-DE", "Deutsch"),
    ("el", "Ελληνικά"),
    ("en-GB", "English (United Kingdom)"),
    ("es-419", "Español (Latinoamérica)"),
    ("es-ES", "Español (España)"),
    ("fa-IR", "فارسی"),
    ("fi-FI", "Suomi"),
    ("fil-PH", "Filipino"),
    ("fr-FR", "Français"),
    ("he-IL", "עברית"),
    ("hi-IN", "हिन्दी"),
    ("hr-HR", "Hrvatski"),
    ("hu-HU", "Magyar"),
    ("hy-AM", "Հայերեն"),
    ("id-ID", "Bahasa Indonesia"),
    ("it-IT", "Italiano"),
    ("ja-JP", "日本語"),
    ("ka", "ქართული"),
    ("km-KH", "ខ្មែរ"),
    ("ko-KR", "한국어"),
    ("lt-LT", "Lietuvių"),
    ("lv-LV", "Latviešu"),
    ("ms-MY", "Bahasa Melayu"),
    ("nb-NO", "Norsk bokmål"),
    ("nl-NL", "Nederlands"),
    ("pl-PL", "Polski"),
    ("pt-BR", "Português (Brasil)"),
    ("pt-PT", "Português (Portugal)"),
    ("ro-RO", "Română"),
    ("ru-RU", "Русский"),
    ("sk-SK", "Slovenčina"),
    ("sq-AL", "Shqip"),
    ("sr-Cyrl", "Српски"),
    ("sv-SE", "Svenska"),
    ("ta", "தமிழ்"),
    ("th-TH", "ไทย"),
    ("uk-UA", "Українська"),
    ("vi", "Tiếng Việt"),
    ("zh-Hans", "简体中文"),
    ("zh-Hant", "繁體中文"),
];

/// Picks the translation for a Windows language tag ("de-AT", "zh-TW", "sr-Cyrl-RS").
fn match_tag(tag: &str) -> Lang {
    let tag = tag.trim();
    let lower = tag.to_ascii_lowercase();
    let lang = lower.split('-').next().unwrap_or("");
    match lang {
        "tr" => return Lang::Tr,
        "en" if lower != "en-gb" => return Lang::En,
        // Right to left: the texts are drawn right, but the window is not mirrored yet, so nobody gets it unasked (they are in the
        // list to choose).
        "ar" | "he" | "iw" | "fa" => return Lang::En,
        _ => {}
    }
    let pick = |code: &str| LOCALES.iter().position(|l| l.0.eq_ignore_ascii_case(code)).map(|i| Lang::Other(i as u16));
    // exact tag first ("pt-BR", "en-GB", "es-ES")
    if let Some(l) = pick(tag) {
        return l;
    }
    let special = match lang {
        "zh" => Some(if ["-tw", "-hk", "-mo", "-hant"].iter().any(|s| lower.contains(s)) { "zh-Hant" } else { "zh-Hans" }),
        "sr" => Some("sr-Cyrl"),
        "no" | "nb" | "nn" => Some("nb-NO"),
        "es" => Some(if lower == "es-es" { "es-ES" } else { "es-419" }),
        "pt" => Some(if lower == "pt-br" { "pt-BR" } else { "pt-PT" }),
        "en" => Some("en-GB"),
        _ => None,
    };
    if let Some(l) = special.and_then(pick) {
        return l;
    }
    // same language, any region ("de-AT" → "de-DE")
    LOCALES
        .iter()
        .position(|l| l.0.split('-').next().is_some_and(|x| x.eq_ignore_ascii_case(lang)))
        .map_or(Lang::En, |i| Lang::Other(i as u16))
}

/// The desktop's language on Linux: the first of `LANGUAGE`, `LC_ALL`, `LC_MESSAGES` and `LANG` that names one, as gettext reads them.
#[cfg(not(windows))]
fn system_lang() -> Lang {
    let var = |n: &str| std::env::var(n).ok();
    let first = |v: Option<String>| v.and_then(|v| v.split(':').find_map(posix_tag));
    first(var("LANGUAGE")).or_else(|| ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().find_map(|n| first(var(n)))).map_or(Lang::En, |t| match_tag(&t))
}

/// A POSIX locale name as a language tag: "pt_BR.UTF-8" is "pt-BR", "sr_RS@latin" "sr-RS"; "C" and "POSIX" name no language.
#[cfg(any(not(windows), test))]
fn posix_tag(locale: &str) -> Option<String> {
    let name = locale.split(['.', '@']).next()?.trim();
    if name.is_empty() || name == "C" || name == "POSIX" {
        return None;
    }
    Some(name.replace('_', "-"))
}

/// The Windows UI language's best translation (English when there is none).
#[cfg(windows)]
fn system_lang() -> Lang {
    use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
    let mut buf = [0u16; 85];
    let n = unsafe { LCIDToLocaleName(GetUserDefaultUILanguage() as u32, Some(&mut buf), 0) };
    if n <= 1 {
        return Lang::En;
    }
    match_tag(&String::from_utf16_lossy(&buf[..n as usize - 1]))
}

// 0 = Tr, 1 = En, 2 + i = LOCALES[i] (resolved; never System).
static ACTIVE: AtomicU16 = AtomicU16::new(0);

// IN A TEST BUILD the language a test sets is its own thread's (every test runs on a thread of its own): one test goes through all
// the languages and loads every locale file, which takes long enough that tests comparing Turkish texts on other threads failed
// now and then in a full run (two different ones in two runs on 2026-11-14, each fine alone). A thread that set nothing reads
// the process's value, which no test changes any more, so it stays Turkish. (The number-format words in rf-core are still one
// value for the process.)
#[cfg(test)]
thread_local! {
    static TEST_ACTIVE: std::cell::Cell<Option<u16>> = const { std::cell::Cell::new(None) };
}

/// Held by a test that switches the language and by a test that compares what rf-core formats (sizes, decimal marks): those words
/// are still the process's, and the test that walks every language made a speed on another thread "44,0 МБ/sn" (Russian's units,
/// Turkish's word) where "MB" was looked for. (A test that failed while holding it leaves the lock usable for the rest.)
#[cfg(test)]
pub(crate) fn hold_language() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Sets the UI language (resolving `System`) and the number-format words in rf-core.
pub fn set(lang: Lang) {
    // the shared crates' own texts (errors of file operations and archives) go through the same translations (issue 1225)
    rf_core::tr::set_translator(t);
    rf_win::tr::set_translator(t);
    rf_archive::tr::set_translator(t);
    let l = lang.resolve();
    let code = match l {
        Lang::Tr | Lang::System => 0,
        Lang::En => 1,
        Lang::Other(i) => 2 + i,
    };
    #[cfg(test)]
    TEST_ACTIVE.set(Some(code));
    #[cfg(not(test))]
    {
        ACTIVE.store(code, Ordering::Relaxed);
        // (the process's, like `ACTIVE`: a test sets it itself)
        gpui_kit::set_directed_lines(["ar", "he-IL", "fa-IR"].contains(&l.code()));
    }
    rf_core::format::set_english(l != Lang::Tr);
    rf_core::format::set_relative_words(relative_words);
    // (the size names of the language, where it has its own: issue 283, "МБ instead of MB" in Russian)
    rf_core::format::set_units(match l {
        Lang::Other(_) => rf_core::format::units_for(l.code()),
        _ => None,
    });
}

/// The words of the relative times ("5 minutes ago") in the active language, for `rf-core` (which has no table of its own).
///
/// "Just now" is the Start panel's own text. The three counted ones are templates ("{n} min ago", "vor {n} Min.", "3 分钟前"),
/// because the place of the number differs: Turkish puts it first ("5 dakika önce"), German and Chinese do not. A language
/// that has not translated them falls back to English, as every other missing text does.
fn relative_words(kind: rf_core::format::Relative) -> &'static str {
    use rf_core::format::Relative;
    match kind {
        Relative::Now => t("Just now"),
        Relative::Minute => ago_template("@ago_minute", "{n} dakika önce", "{n} min ago"),
        Relative::Hour => ago_template("@ago_hour", "{n} saat önce", "{n} h ago"),
        Relative::Day => ago_template("@ago_day", "{n} gün önce", "{n} d ago"),
    }
}

/// A relative time's template: the language's own ("@ago_minute"), else Turkish or English.
fn ago_template(key: &str, tr: &'static str, en: &'static str) -> &'static str {
    if is_tr() {
        return tr;
    }
    template(key).unwrap_or(en)
}

/// The active (resolved) language.
pub fn active() -> Lang {
    #[cfg(test)]
    let code = TEST_ACTIVE.get().unwrap_or_else(|| ACTIVE.load(Ordering::Relaxed));
    #[cfg(not(test))]
    let code = ACTIVE.load(Ordering::Relaxed);
    match code {
        0 => Lang::Tr,
        1 => Lang::En,
        n => Lang::Other(n - 2),
    }
}

pub fn is_tr() -> bool {
    active() == Lang::Tr
}

static EN: LazyLock<HashMap<&'static str, &'static str>> =
    LazyLock::new(|| crate::i18n_en::EN.iter().copied().collect());

/// A Hebrew, Arabic or Persian text that starts with a Latin word ("Dock" and the rest of the sentence) or a placeholder, with a
/// right-to-left mark before it: a line's direction is its first letter's, so such a sentence was laid out left to right. The others
/// need no mark, and texts all in Latin letters (a product's name) get none.
fn directed(text: String) -> String {
    if crate::rtl::has_rtl(&text) && !crate::rtl::first_strong_is_rtl(&text) { format!("\u{200F}{text}") } else { text }
}

/// Parsed locale files, each on first use. Texts are leaked once (a few hundred per language).
static TABLES: LazyLock<Vec<OnceLock<HashMap<u32, &'static str>>>> = LazyLock::new(|| LOCALES.iter().map(|_| OnceLock::new()).collect());

fn table(i: u16) -> Option<&'static HashMap<u32, &'static str>> {
    let cell = TABLES.get(i as usize)?;
    Some(cell.get_or_init(|| {
        let raw: HashMap<String, String> = serde_json::from_str(LOCALES[i as usize].1).unwrap_or_else(|e| {
            log::warn!("i18n: {} unreadable: {e}", LOCALES[i as usize].0);
            HashMap::new()
        });
        raw.into_iter()
            .filter_map(|(k, v)| Some((u32::from_str_radix(&k, 16).ok()?, &*Box::leak(directed(v).into_boxed_str()))))
            .collect()
    }))
}

/// The English words of a text shown in the active language (a setting's name in Spanish: its English name), for a search that
/// finds things by the names people read in English issues, notes and changelogs (issue 381). `None` for English itself and for a
/// text no table has. A table per language from shown text to English, made once.
pub fn english_of(shown: &str) -> Option<&'static str> {
    static MAPS: LazyLock<parking_lot::Mutex<HashMap<u16, &'static HashMap<&'static str, &'static str>>>> =
        LazyLock::new(|| parking_lot::Mutex::new(HashMap::new()));
    let (lang, i) = match active() {
        Lang::En => return None,
        Lang::Tr | Lang::System => (u16::MAX, None),
        Lang::Other(i) => (i, Some(i)),
    };
    let map = *MAPS.lock().entry(lang).or_insert_with(|| {
        let mut m: HashMap<&'static str, &'static str> = HashMap::with_capacity(EN.len());
        for (&tr, &en) in EN.iter() {
            let local = match i {
                None => tr,
                Some(i) => table(i).and_then(|t| t.get(&key_id(tr)).copied()).unwrap_or(en),
            };
            m.entry(named(local)).or_insert(named(en));
        }
        Box::leak(Box::new(m))
    });
    map.get(shown).copied().filter(|en| *en != shown)
}

/// The id of a key: FNV-1a 32 over its UTF-8 bytes (same as the tools in scripts/).
pub fn key_id(key: &str) -> u32 {
    key.bytes().fold(0x811C_9DC5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193))
}

/// The program's name as people read it.
pub const NAME: &str = "Rusty Explorer";
/// The program's name in file names (`rusty-explorer.exe`, `rusty-explorer.log`).
const FILE_NAME: &str = "rusty-explorer";

/// `s` with the program's old name "rustyfiles" changed to [`NAME`], or to [`FILE_NAME`] where it names a file. WHY HERE: the
/// texts and their translations in every language still say "rustyfiles", and a text's key is the id of its translations
/// (`key_id`), so renaming the keys would lose them all; the name is put in when a text is shown instead. Left as they are: a
/// name inside another one (a link, a word joined to it by a hyphen such as `old-rustyfiles`, a path) and the website (`rustyfiles.com`, `.org`).
pub fn renamed(s: &str) -> std::borrow::Cow<'_, str> {
    const OLD: &str = "rustyfiles";
    if !s.as_bytes().windows(OLD.len()).any(|w| w.eq_ignore_ascii_case(OLD.as_bytes())) {
        return std::borrow::Cow::Borrowed(s);
    }
    let (b, mut out, mut i, mut kept) = (s.as_bytes(), String::with_capacity(s.len() + 8), 0, 0);
    while i + OLD.len() <= b.len() {
        if !b[i..i + OLD.len()].eq_ignore_ascii_case(OLD.as_bytes()) {
            i += 1;
            continue;
        }
        let after = &s[i + OLD.len()..];
        let inside = i > 0 && (b[i - 1].is_ascii_alphanumeric() || b"/\\._-".contains(&b[i - 1]));
        let site = after.starts_with(".com") || after.starts_with(".org");
        // a command line ("rustyfiles --state") names the program file too: the command is "rusty-explorer --state"
        let file = after.starts_with(" --") || {
            let rest = after.strip_prefix('-').map(|r| r.trim_start_matches(|c: char| c.is_ascii_alphabetic())).unwrap_or(after);
            [".exe", ".dll", ".log", ".lnk"].iter().any(|x| rest.starts_with(x))
        };
        // an environment variable: the program reads RUSTY_EXPLORER_*, so a text that says RUSTYFILES_DESKTOP_DIR sent people
        // to a name nothing reads (it was shown as "Rusty Explorer_DESKTOP_DIR")
        let variable = &b[i..i + OLD.len()] == b"RUSTYFILES" && after.starts_with('_');
        if !inside && !site {
            out.push_str(&s[kept..i]);
            out.push_str(if variable { "RUSTY_EXPLORER" } else if file { FILE_NAME } else { NAME });
            kept = i + OLD.len();
            // English wrote the old name's possessive without an s ("rustyfiles' own"); the new name takes one
            if !file && after.starts_with("' ") {
                out.push_str("'s");
                kept += 1;
            }
            // Turkish: after the old name's voiceless "s" the locative and ablative took "'ta"/"'tan"; after the new name's "r"
            // they take "'da"/"'dan" ("Explorer'da"). The vowel suffixes ('ı, 'ın, 'a, 'lar) fit both names as they are.
            if !file {
                for apostrophe in ["'", "\u{2019}"] {
                    if after.strip_prefix(apostrophe).is_some_and(|r| r.starts_with("ta")) {
                        out.push_str(apostrophe);
                        out.push('d');
                        kept += apostrophe.len() + 1;
                        break;
                    }
                }
            }
        }
        i += OLD.len();
    }
    out.push_str(&s[kept..]);
    std::borrow::Cow::Owned(out)
}

/// [`renamed`] for a text that lives for the whole run: made once per text and kept.
fn named(s: &'static str) -> &'static str {
    static MADE: LazyLock<parking_lot::Mutex<HashMap<usize, &'static str>>> = LazyLock::new(|| parking_lot::Mutex::new(HashMap::new()));
    match renamed(s) {
        std::borrow::Cow::Borrowed(_) => s,
        std::borrow::Cow::Owned(o) => *MADE.lock().entry(s.as_ptr() as usize).or_insert_with(|| Box::leak(o.into_boxed_str())),
    }
}

/// Every key to the Turkish text it names: an English one ("New folder"), one of `i18n_en::KEYS` for an English that several
/// Turkish texts share ("Home #2"), and a Turkish one, which names itself.
static SOURCE: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    let mut m = HashMap::with_capacity(crate::i18n_en::EN.len() * 2 + crate::i18n_en::KEYS.len());
    for &(tr, en) in crate::i18n_en::EN {
        m.entry(en).or_insert(tr);
    }
    for &(key, tr) in crate::i18n_en::KEYS {
        m.insert(key, tr);
    }
    for &(tr, _) in crate::i18n_en::EN {
        m.insert(tr, tr);
    }
    m
});

/// The Turkish text `key` names (the one its translations are filed under), None when the table does not have it.
fn source(key: &str) -> Option<&'static str> {
    SOURCE.get(key).copied()
}

/// Whether the table has the text `key` names (an English key, a key of `KEYS` or a Turkish text).
#[cfg(test)]
pub fn knows(key: &str) -> bool {
    source(key).is_some()
}

/// The Turkish text a key names, as the table has it (the key itself when the table does not have it): for tests of code that is
/// handed a translator instead of calling [`t`].
#[cfg(test)]
pub fn turkish(key: &'static str) -> &'static str {
    source(key).unwrap_or(key)
}

/// The English text a key names, None when the table does not have it.
#[cfg(test)]
pub fn english(key: &str) -> Option<&'static str> {
    source(key).and_then(|tr| EN.get(tr).copied())
}

/// For tests that compare texts: the interface language is one process-wide value and one test here switches it for a few
/// milliseconds, so a test that reads the Turkish keys runs its body again when the language was not Turkish all the way through.
#[cfg(test)]
pub(crate) fn while_turkish(body: impl Fn()) {
    for _ in 0..400 {
        if is_tr() {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(&body));
            if is_tr() {
                if let Err(e) = result {
                    std::panic::resume_unwind(e);
                }
                return;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the interface language did not settle on Turkish");
}

/// Looks `key` up in the active language (None when missing). In Turkish it is None for a key that is the Turkish text itself.
fn lookup(key: &str) -> Option<&'static str> {
    let tr = source(key)?;
    match active() {
        Lang::Tr | Lang::System => (tr != key).then_some(tr),
        Lang::En => EN.get(tr).copied(),
        Lang::Other(i) => table(i).and_then(|t| t.get(&key_id(tr)).copied()).or_else(|| EN.get(tr).copied()),
    }
    .map(named)
}

/// Translates a key (its English, see the module's note). Missing entries fall back to English, then to the key itself.
pub fn t(key: &'static str) -> &'static str {
    if is_tr() {
        return named(source(key).unwrap_or(key));
    }
    match lookup(key) {
        Some(s) => s,
        None => {
            log::debug!("i18n: missing text for {key:?}");
            named(key)
        }
    }
}

/// [`t`] for a tooltip with its key at the end ("Undo  (Ctrl+Z)"): a language that has no entry for the whole text gets the
/// words translated on their own and the key as it is, instead of the untranslated text (issue 415: Undo and Redo's buttons said
/// "Geri al" in Polish).
pub fn t_tip(text: &'static str) -> String {
    if let Some(s) = lookup(text) {
        return s.to_string();
    }
    if is_tr() && source(text).is_some() {
        return named(text).to_string();
    }
    match text.split_once("  (") {
        Some((words, key)) => format!("{}  ({key}", t(words)),
        None => t(text).to_string(),
    }
}

/// Inline pair for the rare Turkish word that needs two different English translations
/// (e.g. "Açık" = "Light" theme vs "On" toggle). Other languages key it by the English text.
pub fn tx(tr: &'static str, en: &'static str) -> &'static str {
    named(match active() {
        Lang::Tr | Lang::System => tr,
        Lang::En => en,
        Lang::Other(i) => table(i).and_then(|t| t.get(&key_id(&format!("en:{en}"))).copied()).unwrap_or(en),
    })
}

/// Translates a dynamic string that may be a known Turkish text (error messages from the
/// lower crates, group labels, built-in tag names...). `"Klasör bulunamadı: C:\x"` is handled by
/// translating the part before the first `": "`. Unknown strings are returned unchanged.
/// A text that ends with a code in brackets, "<text> (kod <number>)": the text and the number.
fn coded(s: &str) -> Option<(&str, &str)> {
    let (head, code) = s.strip_suffix(')')?.rsplit_once(" (kod ")?;
    (!head.is_empty() && !code.is_empty() && code.chars().all(|c| c.is_ascii_digit() || c == '-')).then_some((head, code))
}

///
/// Only a Turkish text is looked up, as before the code named its texts in English: what comes here is also a name of the user's
/// (a folder's in a tab's title, a tag's), and a folder called "files" was shown as "Dateien" once English keys were looked up.
/// A text the code made from an English key goes through [`t`] instead.
pub fn td(s: &str) -> String {
    renamed(&td_raw(s)).into_owned()
}

fn td_raw(s: &str) -> String {
    if is_tr() {
        return s.to_string();
    }
    // (a Turkish text of the table, never an English key: see `td`)
    let lookup = |s: &str| if source(s) == Some(s) { lookup(s) } else { None };
    if let Some(t) = lookup(s) {
        return t.to_string();
    }
    // "<text> (kod 87)": a text with a system code after it. The number makes the whole text one nobody listed, so it was shown in
    // Turkish in every language (issue 23, a user of the English interface, with a picture: "Listeleme hatası (kod 87)").
    if let Some((head, code)) = coded(s) {
        return format!("{} ({} {code})", lookup(head).unwrap_or(head), lookup("kod").unwrap_or("code"));
    }
    // "<what>: <why>", each part on its own: an FTP error is "InternetConnect: zaman aşımı", whose first part is a name and whose
    // second is listed (issue 376: the reason stayed Turkish in the English interface)
    if s.contains(": ") {
        let parts: Vec<&str> = s.split(": ").collect();
        if parts.iter().any(|p| lookup(p).is_some()) {
            return parts.iter().map(|p| lookup(p).unwrap_or(p)).collect::<Vec<_>>().join(": ");
        }
    }
    s.to_string()
}

/// A counted / templated text of a non-Turkish, non-English language ("@items_one"...).
fn template(key: &str) -> Option<&'static str> {
    match active() {
        Lang::Other(i) => table(i).and_then(|t| t.get(&key_id(key)).copied()),
        _ => None,
    }
}

/// Percentage in the UI language's order: Turkish "%53", English "53%", French "53 %".
pub fn pct(v: f32) -> String {
    let v = format!("{v:.0}");
    match active() {
        Lang::Tr | Lang::System => format!("%{v}"),
        _ => template("@percent").unwrap_or("{v}%").replace("{v}", &v),
    }
}

fn counted(n: usize, tr: &str, one: &str, other: &str, en_one: &str, en_other: &str) -> String {
    match active() {
        Lang::Tr | Lang::System => tr.replace("{n}", &n.to_string()),
        _ => {
            let fallback = if n == 1 { en_one } else { en_other };
            template(if n == 1 { one } else { other }).unwrap_or(fallback).replace("{n}", &n.to_string())
        }
    }
}

/// "1 öğe" / "5 öğe" (Tr), "1 item" / "5 items" (En).
pub fn items(n: usize) -> String {
    counted(n, "{n} öğe", "@items_one", "@items_other", "{n} item", "{n} items")
}

/// "3 öğe seçildi" / "3 items selected".
pub fn items_selected(n: usize) -> String {
    counted(n, "{n} öğe seçildi", "@selected_one", "@selected_other", "{n} item selected", "{n} items selected")
}

#[macro_export]
macro_rules! t {
    ($s:literal) => {
        $crate::i18n::t($s)
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_posix_locale_names_its_language() {
        assert_eq!(posix_tag("pt_BR.UTF-8").as_deref(), Some("pt-BR"));
        assert_eq!(posix_tag("sr_RS@latin").as_deref(), Some("sr-RS"));
        assert_eq!(posix_tag("de").as_deref(), Some("de"));
        for none in ["C", "C.UTF-8", "POSIX", "", ".UTF-8", "@euro"] {
            assert_eq!(posix_tag(none), None, "{none:?}");
        }
        assert_eq!(match_tag(&posix_tag("tr_TR.UTF-8").unwrap()), Lang::Tr);
    }

    #[test]
    fn the_old_name_in_a_text_reads_as_the_new_one_except_in_links_and_the_website() {
        assert_eq!(renamed("rustyfiles'ı yeniden başlat"), "Rusty Explorer'ı yeniden başlat");
        assert_eq!(renamed("Restart rustyfiles"), "Restart Rusty Explorer");
        assert_eq!(renamed("rustyfiles' own list"), "Rusty Explorer's own list");
        assert_eq!(renamed("rustyfiles'ın ayarları"), "Rusty Explorer'ın ayarları", "a Turkish ending is not a possessive s");
        assert_eq!(renamed("rustyfiles'ta aç"), "Rusty Explorer'da aç", "after the r, -ta becomes -da");
        assert_eq!(renamed("rustyfiles'tan çık"), "Rusty Explorer'dan çık");
        assert_eq!(renamed("rustyfiles\u{2019}ta"), "Rusty Explorer\u{2019}da");
        assert_eq!(renamed("rustyfiles'a ve rustyfiles'lar"), "Rusty Explorer'a ve Rusty Explorer'lar", "vowel endings fit as they are");
        assert_eq!(renamed("rustyfilesin asetukset"), "Rusty Explorerin asetukset", "a word ending stays on");
        assert_eq!(renamed("Rustyfiles-Fenster"), "Rusty Explorer-Fenster");
        assert_eq!(renamed("end rustyfiles.exe and rustyfiles-shellguard.exe"), "end rusty-explorer.exe and rusty-explorer-shellguard.exe");
        assert_eq!(renamed("see rustyfiles.com, not rustyfiles.org"), "see rustyfiles.com, not rustyfiles.org");
        assert_eq!(renamed("github.com/owner/rustyfiles and old-rustyfiles"), "github.com/owner/rustyfiles and old-rustyfiles");
        assert_eq!(renamed("\"rustyfiles --state\" prints"), "\"rusty-explorer --state\" prints", "a command line names the file");
        assert_eq!(renamed("«rustyfiles --state» affiche"), "«rusty-explorer --state» affiche");
        assert_eq!(renamed("was not given RUSTYFILES_DESKTOP_DIR"), "was not given RUSTY_EXPLORER_DESKTOP_DIR", "the variable the program reads");
        assert_eq!(renamed("Rustyfiles_x"), "Rusty Explorer_x", "only the upper-case name is a variable");
        assert!(matches!(renamed("nothing to change"), std::borrow::Cow::Borrowed(_)));
        // a text that lives for the run is made once
        let text = "rustyfiles hazır";
        assert!(std::ptr::eq(named(text), named(text)));
    }

    #[test]
    fn en_keys_unique_and_nonempty() {
        let mut seen = std::collections::HashSet::new();
        for (tr, en) in crate::i18n_en::EN {
            assert!(seen.insert(*tr), "duplicate key {tr:?}");
            assert!(!en.is_empty(), "empty English for {tr:?}");
        }
        assert_eq!(EN.len(), crate::i18n_en::EN.len());
    }

    /// An English that several Turkish texts share names one of them only through `KEYS`: each of them has its own key there, the
    /// plain English among them, and every key names a Turkish text of that English (a new text whose English another one has
    /// already would otherwise take its Turkish text and translations from whichever came first).
    #[test]
    fn every_shared_english_has_a_key_for_each_text() {
        let keys: HashMap<&str, &str> = crate::i18n_en::KEYS.iter().copied().collect();
        assert_eq!(keys.len(), crate::i18n_en::KEYS.len(), "a key stands twice in KEYS");
        let mut by_en: HashMap<&str, Vec<&str>> = HashMap::new();
        for &(tr, en) in crate::i18n_en::EN {
            by_en.entry(en).or_default().push(tr);
        }
        for (en, trs) in by_en.iter().filter(|(_, v)| v.len() > 1) {
            assert!(keys.contains_key(en), "{en:?} is the English of {trs:?}: KEYS says which of them the plain English names");
            for tr in trs {
                assert!(keys.values().any(|v| v == tr), "{tr:?} shares the English {en:?} and has no key in KEYS");
            }
        }
        for (key, tr) in &keys {
            let en = EN.get(tr).unwrap_or_else(|| panic!("KEYS names {tr:?}, which the table does not have"));
            assert!(*key == *en || key.strip_prefix(en).is_some_and(|n| n.starts_with(" #")), "{key:?} is not a key of {en:?}");
            assert!(!EN.contains_key(key), "the key {key:?} is a Turkish text too");
        }
    }

    #[test]
    fn ids_match_the_tools() {
        // python: fnv1a32("Aranacak metin") in scripts → 29b4f21c
        assert_eq!(format!("{:08x}", key_id("Aranacak metin")), "29b4f21c");
    }

    /// The shared crates name their texts in English and translate them where they make them (`tr("...")`): every such text has
    /// its Turkish in the table, or a Turkish user reads it in English.
    #[test]
    fn the_shared_crates_texts_have_their_turkish() {
        let sources = [
            include_str!("../../rf-win/src/listing.rs"),
            include_str!("../../rf-win/src/hash.rs"),
            include_str!("../../rf-win/src/drives.rs"),
            include_str!("../../rf-win/src/volume.rs"),
            include_str!("../../rf-win/src/git.rs"),
            include_str!("../../rf-win/src/known.rs"),
            include_str!("../../rf-win/src/fastcopy.rs"),
            include_str!("../../rf-win/src/props.rs"),
            include_str!("../../rf-win/src/ftp.rs"),
            include_str!("../../rf-win/src/ftp_os.rs"),
            include_str!("../../rf-linux/src/copy_os.rs"),
            include_str!("../../rf-linux/src/fileops.rs"),
            include_str!("../../rf-linux/src/ftp_os.rs"),
            include_str!("../../rf-linux/src/network.rs"),
            include_str!("../../rf-linux/src/recycle.rs"),
            include_str!("../../rf-core/src/history.rs"),
            include_str!("../../rf-core/src/propcols.rs"),
            include_str!("../../rf-archive/src/lib.rs"),
            include_str!("../../rf-archive/src/edit.rs"),
            include_str!("../../rf-archive/src/zipwrite.rs"),
            include_str!("../../rf-archive/src/winrar.rs"),
        ];
        let mut checked = 0;
        for src in sources {
            let code = src.split("#[cfg(test)]").next().unwrap();
            for marker in ["tr::tr(\"", "tr(\""] {
                let mut rest = code;
                while let Some(i) = rest.find(marker) {
                    let after = &rest[i + marker.len()..];
                    let end = after.find('"').unwrap();
                    assert!(knows(&after[..end]), "no Turkish for {:?}", &after[..end]);
                    checked += 1;
                    rest = &after[end..];
                }
            }
        }
        // the constants the crates translate where they use them, and the property labels the app translates when it shows them
        for key in [rf_core::propcols::UNSPECIFIED, rf_win::fastcopy::NOT_VERIFIED, rf_win::fastcopy::VERIFYING] {
            assert!(knows(key), "no Turkish for {key:?}");
        }
        assert!(checked > 40, "only {checked} texts found: the markers moved?");
    }

    #[test]
    fn codes_round_trip_and_windows_tags_match() {
        assert_eq!(Lang::from_code("tr"), Lang::Tr);
        assert_eq!(Lang::from_code("en"), Lang::En);
        assert_eq!(Lang::from_code("system"), Lang::System);
        assert_eq!(Lang::from_code("xx-YY"), Lang::System);
        assert_eq!(match_tag("tr-TR"), Lang::Tr);
        assert_eq!(match_tag("en-US"), Lang::En);
        for l in Lang::all() {
            assert_eq!(Lang::from_code(l.code()), l);
            assert!(!l.native_name().is_empty());
        }
        // right-to-left languages can be chosen, but the system's language does not choose them yet
        for code in ["ar", "he-IL", "fa-IR"] {
            assert!(Lang::all().iter().any(|l| l.code() == code), "{code}");
        }
        assert_eq!(match_tag("he-IL"), Lang::En);
        assert_eq!(directed("Dock כבוי".into()), "\u{200F}Dock כבוי");
        for same in ["כבוי Dock", "DirectLook", "Zuletzt geöffnet", ""] {
            assert_eq!(directed(same.into()), same);
        }
        assert_eq!(match_tag("ar-SA"), Lang::En);
        if let Some(i) = LOCALES.iter().position(|l| l.0 == "de-DE") {
            assert_eq!(match_tag("de-AT"), Lang::Other(i as u16));
        }
        if let Some(i) = LOCALES.iter().position(|l| l.0 == "zh-Hant") {
            assert_eq!(match_tag("zh-TW"), Lang::Other(i as u16));
        }
        if let Some(i) = LOCALES.iter().position(|l| l.0 == "es-419") {
            assert_eq!(match_tag("es-MX"), Lang::Other(i as u16));
        }
    }

    #[test]
    fn turkish_is_identity_and_english_translates() {
        // One test mutates the global language; keep everything in it.
        let _language = hold_language();
        set(Lang::Tr);
        for (tr, _) in crate::i18n_en::EN {
            assert_eq!(t(tr), renamed(tr), "a Turkish key shows itself, with the new name");
        }
        // an English key shows its Turkish text, and so does a key of an English two texts share
        assert_eq!(t("New folder"), "Yeni klasör");
        assert_eq!(t("Delete"), "Sil");
        assert_eq!(t("Delete #2"), "Silme");
        assert_eq!(t_tip("Undo  (Ctrl+Z)"), "Geri al  (Ctrl+Z)");
        // a name of the user's is not taken for an English key (a folder called "files" stays "files")
        assert_eq!(td("Files"), "Files");
        assert_eq!(td("Klasör bulunamadı: C:/x"), "Klasör bulunamadı: C:/x");
        assert_eq!(t("A text no table has"), "A text no table has");
        assert_eq!(items(1), "1 öğe");
        assert_eq!(pct(53.), "%53");
        set(Lang::En);
        assert_eq!(t("Yeni klasör"), "New folder");
        assert_eq!(t("New folder"), "New folder");
        assert_eq!(t("Delete #2"), "Delete");
        assert_eq!(td("Files"), "Files");
        assert_eq!(td("Dosyalar"), "Files");
        assert_eq!(items(1), "1 item");
        assert_eq!(items(3), "3 items");
        assert_eq!(items_selected(2), "2 items selected");
        assert_eq!(pct(53.), "53%");
        assert_eq!(td("Klasör bulunamadı: C:/x"), "Folder not found: C:/x");
        // a text with a system code after it is translated around its number
        assert_eq!(td("Listeleme hatası (kod 87)"), "Listing error (code 87)");
        // issue 376: every part of "<step>: <reason>" (FTP's errors), a name that is not listed kept as it is
        assert_eq!(td("FTP bağlantısı: zaman aşımı"), "FTP connection: timed out");
        assert_eq!(td("InternetConnect: zaman aşımı"), "InternetConnect: timed out");
        assert_eq!(td("FTP listeleme: bağlantı kesildi"), "FTP listing: the connection was lost");
        assert_eq!(td("Listeleme hatası (kod -5)"), "Listing error (code -5)");
        assert_eq!(td("bilinmeyen bir metin (kod 3)"), "bilinmeyen bir metin (code 3)", "a text nobody listed keeps its words");
        assert_eq!(td("rapor (kod yok).txt"), "rapor (kod yok).txt", "a file's name that only looks like it is left alone");
        assert_eq!(coded("Listeleme hatası (kod 87)"), Some(("Listeleme hatası", "87")));
        assert_eq!(coded("(kod 87)"), None);
        assert_eq!(coded("Listeleme hatası (kod )"), None);
        assert_eq!(td("kullanıcı dosyası.txt"), "kullanıcı dosyası.txt");
        assert_eq!(rf_core::format::size(1536), "1.50 KB");
        // the relative times of the file list follow the UI language, not just "Turkish or not"
        assert_eq!(relative_words(rf_core::format::Relative::Now), "Just now");
        assert_eq!(
            relative_words(rf_core::format::Relative::Minute),
            "{n} min ago"
        );
        assert_eq!(relative_words(rf_core::format::Relative::Day), "{n} d ago");
        // every locale file: readable, and a missing text falls back to English
        for i in 0..LOCALES.len() as u16 {
            set(Lang::Other(i));
            assert!(!table(i).unwrap().is_empty(), "{} is empty or unreadable", LOCALES[i as usize].0);
            assert!(!t("Yeni klasör").is_empty());
            assert!(items(5).contains('5'));
            // issue 381: a shown name leads to its English one (the settings search)
            let shown = t("Yeni klasör");
            assert!(shown == "New folder" || english_of(shown) == Some("New folder"), "{}: {shown}", LOCALES[i as usize].0);
            // every locale has the three counted relative times, and the number is in them
            for kind in [
                rf_core::format::Relative::Minute,
                rf_core::format::Relative::Hour,
                rf_core::format::Relative::Day,
            ] {
                let words = relative_words(kind);
                assert!(
                    words.contains("{n}"),
                    "{}: {words:?} has no number",
                    LOCALES[i as usize].0
                );
            }
        }
        if let Some(i) = LOCALES.iter().position(|l| l.0 == "zh-Hans") {
            set(Lang::Other(i as u16));
            assert_eq!(
                relative_words(rf_core::format::Relative::Minute),
                "{n} 分钟前"
            );
            assert_eq!(
                relative_words(rf_core::format::Relative::Hour),
                "{n} 小时前"
            );
            assert_eq!(relative_words(rf_core::format::Relative::Day), "{n} 天前");
        }
        set(Lang::Tr);
        assert_eq!(td("Listeleme hatası (kod 87)"), "Listeleme hatası (kod 87)", "Turkish is the text itself");
        assert_eq!(english_of("Yeni klasör"), Some("New folder"));
        assert_eq!(english_of("bambaşka bir metin"), None);
        assert_eq!(rf_core::format::size(1536), "1,50 KB");
        assert_eq!(relative_words(rf_core::format::Relative::Now), "Az önce");
        assert_eq!(
            relative_words(rf_core::format::Relative::Minute),
            "{n} dakika önce"
        );
    }
}
