//! Tests of where GPUI breaks lines (our change in vendor/gpui-pre): they fail if an update of GPUI loses it.

use gpui_kit::{LineFragment, NoopTextSystem, TextSystem, font, px};
use std::sync::Arc;

/// `text` in lines of `width` characters, with a text system whose characters are all equally wide.
fn lines(text: &str, width: usize) -> Vec<&str> {
    let system = Arc::new(TextSystem::new(Arc::new(NoopTextSystem::new())));
    let mut wrapper = system.line_wrapper(font("any"), px(10.));
    // (600/1000 of the size is one character there)
    let ends: Vec<usize> = wrapper.wrap_line(&[LineFragment::text(text)], px(6. * width as f32 + 1.), Default::default()).map(|b| b.ix).collect();
    let mut from = 0;
    let mut out = Vec::new();
    for end in ends.into_iter().chain([text.len()]) {
        out.push(&text[from..end]);
        from = end;
    }
    out
}

#[test]
fn thai_breaks_between_words() {
    assert_eq!(lines("ผู้ใช้สามารถเปิดโฟลเดอร์งานได้", 14), ["ผู้ใช้สามารถ", "เปิดโฟลเดอร์", "งานได้"]);
    // the phrase after a space begins on the same line, where it used to move to the next one whole
    assert_eq!(lines("แอป เปิดโฟลเดอร์", 10), ["แอป เปิด", "โฟลเดอร์"]);
}

/// Lao, Khmer and Burmese are written without spaces between words as well, and have dictionaries of their own.
#[test]
fn lao_khmer_and_burmese_break_between_words() {
    // open | file | new
    assert_eq!(lines("ເປີດເອກະສານໃໝ່", 11), ["ເປີດເອກະສານ", "ໃໝ່"]);
    assert_eq!(lines("ເປີດເອກະສານໃໝ່", 9), ["ເປີດ", "ເອກະສານ", "ໃໝ່"]);
    assert_eq!(lines("បើកឯកសារថ្មី", 8), ["បើកឯកសារ", "ថ្មី"]);
    assert_eq!(lines("បើកឯកសារថ្មី", 7), ["បើក", "ឯកសារ", "ថ្មី"]);
    // computer | (object) | open
    assert_eq!(lines("ကွန်ပျူတာကိုဖွင့်", 12), ["ကွန်ပျူတာကို", "ဖွင့်"]);
}

#[test]
fn a_word_longer_than_the_line_is_still_cut() {
    assert!(lines("โฟลเดอร์", 4).len() > 1);
}

#[test]
fn other_text_breaks_as_before() {
    assert_eq!(lines("open the folder", 9), ["open the ", "folder"]);
    assert_eq!(lines("เปิด file.txt", 9), ["เปิด ", "file.txt"]);
}
