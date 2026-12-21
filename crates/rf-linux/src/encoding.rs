//! rf-win's `encoding`: text of unknown encoding, for previews. UTF-8 when it is; otherwise the "ANSI" code page Windows gives the
//! user's language, because such a file almost always came from Windows (Linux itself writes UTF-8): an old Turkish text is
//! Windows-1254, a Thai one Windows-874. The language is the locale's (`LC_ALL`, `LC_CTYPE`, `LANG`).

use std::sync::OnceLock;

/// The code page Windows uses by default for a language (`th`, `tr_TR`), as its "Language for non-Unicode programs" sets it.
fn codepage_for(locale: &str) -> u32 {
    let lang = locale.split(['.', '@']).next().unwrap_or("").to_ascii_lowercase();
    let (l, region) = lang.split_once('_').unwrap_or((lang.as_str(), ""));
    match l {
        "th" => 874,
        "ja" => 932,
        "zh" if matches!(region, "tw" | "hk" | "mo") => 950,
        "zh" => 936,
        "ko" => 949,
        "cs" | "hu" | "pl" | "ro" | "sk" | "sl" | "hr" | "bs" | "sq" => 1250,
        "ru" | "uk" | "be" | "bg" | "mk" | "sr" | "kk" | "ky" | "mn" | "tt" => 1251,
        "el" => 1253,
        "tr" | "az" => 1254,
        "he" | "yi" => 1255,
        "ar" | "fa" | "ur" => 1256,
        "et" | "lt" | "lv" => 1257,
        "vi" => 1258,
        _ => 1252,
    }
}

fn locale() -> String {
    ["LC_ALL", "LC_CTYPE", "LANG"].iter().filter_map(|v| std::env::var(v).ok()).find(|s| !s.is_empty()).unwrap_or_default()
}

pub fn legacy_ansi_codepage() -> u32 {
    static CP: OnceLock<u32> = OnceLock::new();
    *CP.get_or_init(|| codepage_for(&locale()))
}

fn encoding_of(cp: u32) -> &'static encoding_rs::Encoding {
    let label = match cp {
        874 => "windows-874".to_string(),
        932 => "shift_jis".into(),
        936 => "gbk".into(),
        949 => "euc-kr".into(),
        950 => "big5".into(),
        _ => format!("windows-{cp}"),
    };
    encoding_rs::Encoding::for_label(label.as_bytes()).unwrap_or(encoding_rs::WINDOWS_1252)
}

fn decode(raw: &[u8], cp: u32) -> String {
    encoding_of(cp).decode_without_bom_handling(raw).0.into_owned()
}

/// Text from bytes of unknown encoding: UTF-8 if valid (a truncated trailing sequence is tolerated, since previews read only the
/// head of a file), otherwise the legacy ANSI page.
pub fn decode_text(raw: &[u8]) -> String {
    match std::str::from_utf8(raw) {
        Ok(s) => s.to_string(),
        Err(e) if e.error_len().is_none() => String::from_utf8_lossy(&raw[..e.valid_up_to()]).into_owned(),
        Err(_) => decode(raw, legacy_ansi_codepage()),
    }
}

/// True when the user's regional format is Turkish (sorting then treats `I` as capital `ı`). On Linux: the locale's language.
pub fn user_locale_is_turkish() -> bool {
    let l = std::env::var("LC_COLLATE").ok().filter(|s| !s.is_empty()).unwrap_or_else(locale);
    l.to_ascii_lowercase().starts_with("tr")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_has_windows_code_page() {
        assert_eq!(codepage_for("th_TH.UTF-8"), 874);
        assert_eq!(codepage_for("tr_TR.UTF-8"), 1254);
        assert_eq!(codepage_for("zh_TW.UTF-8"), 950);
        assert_eq!(codepage_for("zh_CN.UTF-8"), 936);
        assert_eq!(codepage_for("ru_RU"), 1251);
        assert_eq!(codepage_for("en_US.UTF-8"), 1252);
        assert_eq!(codepage_for("C"), 1252);
        assert_eq!(codepage_for(""), 1252);
    }

    #[test]
    fn old_turkish_and_thai_text_and_utf8() {
        // "Şirket ığüşöç" in Windows-1254, "ไทย" in Windows-874
        let tr = [0xDE, b'i', b'r', b'k', b'e', b't', b' ', 0xFD, 0xF0, 0xFC, 0xFE, 0xF6, 0xE7];
        assert_eq!(decode(&tr, 1254), "Şirket ığüşöç");
        assert_eq!(decode(&[0xE4, 0xB7, 0xC2], 874), "ไทย");
        assert_eq!(decode_text("Şirket".as_bytes()), "Şirket");
        let mut cut = "abcş".as_bytes().to_vec();
        cut.pop();
        assert_eq!(decode_text(&cut), "abc");
        // whatever the locale, bytes that are not UTF-8 become text and never panic
        assert!(!decode_text(&[0xFF, 0xFE, 0x00, 0x80]).is_empty());
    }
}
