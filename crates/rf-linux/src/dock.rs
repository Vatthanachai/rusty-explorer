//! The parts of rf-win's dock that are only arithmetic and that rf-app uses outside the dock too: the rectangle menus are placed
//! with, the size the settings file keeps, the spring of the animations. The dock itself is Windows' alone: rf-app leaves it out on
//! Linux (its `dock/off.rs`). The files are rf-win's own, as in `lib.rs`.

// (`hover` and `magnify`: what the tests of `size` are written with)
#[path = "../../rf-win/src/dock/hover.rs"]
pub mod hover;
#[path = "../../rf-win/src/dock/layout.rs"]
pub mod layout;
#[path = "../../rf-win/src/dock/magnify.rs"]
pub mod magnify;
#[path = "../../rf-win/src/dock/size.rs"]
pub mod size;
#[path = "../../rf-win/src/dock/size_live.rs"]
pub mod size_live;
#[path = "../../rf-win/src/dock/spring.rs"]
pub mod spring;
// (what `size_live` works out the widest right island with)
#[path = "../../rf-win/src/dock/tray_order.rs"]
pub mod tray_order;
#[path = "../../rf-win/src/dock/tray_strip.rs"]
pub mod tray_strip;

/// rf-win's `monitors` asks Windows which monitor a window is on, by its handle. Linux gives rf-app no handle (see `window`): rf-app
/// takes the display GPUI reports.
pub mod monitors {
    pub fn monitor_of_window(_hwnd: isize) -> Option<isize> {
        None
    }
}

/// rf-win's `startlist`: the order the Start panel sorts names in (Turkish letters included). The panel is the dock's, which Linux
/// does not have, but rf-app sorts folder names with the same order. Copied, not shared: rf-win's file also sorts its `apps::App`,
/// which Linux does not have yet.
pub mod startlist {
    use std::cmp::Ordering;

    /// The Turkish alphabet in the order of CLDR's `tr` collation.
    const TURKISH: &str = "abcçdefgğhıijklmnoöpqrsştuüvwxyz";

    /// What a character sorts as, ahead of letters: symbols, then digits, then letters in the alphabet's order.
    fn rank(c: char, turkish: bool) -> u32 {
        let lower = fold_case(c, turkish);
        if let Some(i) = if turkish { TURKISH.chars().position(|a| a == lower) } else { None } {
            return 1_000 + i as u32;
        }
        if lower.is_ascii_digit() {
            return 500 + lower as u32 - '0' as u32;
        }
        if lower.is_alphabetic() {
            let base = strip_accent(lower);
            if base.is_ascii_lowercase() {
                // the same slots as the Turkish letters of the same name, so a Turkish `c` and a Turkish `ç` are neighbours too
                let i = if turkish { TURKISH.chars().position(|a| a == base).unwrap_or(0) } else { base as usize - 'a' as usize };
                return 1_000 + i as u32;
            }
            // another alphabet: after the Latin letters, by code point
            return 2_000 + lower as u32;
        }
        // spaces and punctuation, by code point, before the digits
        (lower as u32).min(499)
    }

    /// Lower case by the language's rules: in Turkish `I` is the dotless `ı` and `İ` is the dotted `i`.
    fn fold_case(c: char, turkish: bool) -> char {
        match (c, turkish) {
            ('I', true) => 'ı',
            ('İ', _) => 'i',
            _ => c.to_lowercase().next().unwrap_or(c),
        }
    }

    /// A letter without its mark, for languages without that letter in their alphabet.
    fn strip_accent(c: char) -> char {
        match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' | 'ı' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            'ş' => 's',
            'ğ' => 'g',
            other => other,
        }
    }

    /// The sort key of a name: one rank per character. Names are compared by this first, so `Çalış` comes after `Cep` and before `Dosya`
    /// in Turkish, and `ı` before `i`.
    pub fn key(name: &str, turkish: bool) -> Vec<u32> {
        name.trim().chars().map(|c| rank(c, turkish)).collect()
    }

    /// The order of two names.
    pub fn compare(a: &str, b: &str, turkish: bool) -> Ordering {
        key(a, turkish)
            .cmp(&key(b, turkish))
            // the same letters in a different case or with different marks: a stable, deterministic order
            .then_with(|| a.to_lowercase().cmp(&b.to_lowercase()))
            .then_with(|| a.cmp(b))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn dotted_and_dotless_i_are_different_letters_in_turkish() {
            assert_eq!(compare("Işık", "İzle", true), Ordering::Less);
            assert_eq!(compare("ılık", "ilik", true), Ordering::Less);
            assert_eq!(key("I", false), key("i", false));
            assert_ne!(key("I", true), key("i", true));
            assert_eq!(key("İ", true), key("i", true));
        }

        #[test]
        fn turkish_letters_sort_where_the_turkish_alphabet_puts_them() {
            assert_eq!(compare("Çalış", "Cep", true), Ordering::Greater);
            assert_eq!(compare("Çalış", "Dosya", true), Ordering::Less);
        }
    }
}

/// rf-win's `startrecent` reads Windows' Recent folder of shortcuts. The desktop's recent files on Linux are in one file
/// (`recently-used.xbel`), not read yet: there is no folder to watch, and nothing says the list is switched off.
pub mod startrecent {
    use std::path::PathBuf;

    pub fn recent_dir() -> Option<PathBuf> {
        None
    }

    pub fn recent_tracking_on() -> bool {
        true
    }
}
