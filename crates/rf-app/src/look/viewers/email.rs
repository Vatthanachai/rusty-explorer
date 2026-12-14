//! E-mail files (.eml): subject, sender, recipients, date, the attachments and the message text
//! (the plain part, or text taken from the HTML part).

use gpui_kit::base::SelectableText;
use gpui_kit::component::text::{TextView, TextViewState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::look::viewer::{Prepared, Probe, Viewer};
use crate::t;

const READ_MAX: u64 = 32 << 20;
/// The most of a message's text that is drawn (bytes). The toolkit lays all of a selectable text out at once: a 31 MB message held
/// DirectLook at 1.2 GB (plan item 3, docs/hardening-plan.th.md). A mail that long is a log or a dump; the start is what tells.
const SHOWN_MAX: usize = 256 << 10;

/// The start of `body` that is drawn, cut at a line's end before [`SHOWN_MAX`], and how many bytes are left out.
fn shown(body: &str) -> (SharedString, usize) {
    if body.len() <= SHOWN_MAX {
        return (SharedString::from(body.to_string()), 0);
    }
    let mut end = SHOWN_MAX;
    while !body.is_char_boundary(end) {
        end -= 1;
    }
    // (a line that long has no end to cut at: then within it)
    if let Some(nl) = body[..end].rfind('\n').filter(|&n| n > SHOWN_MAX / 2) {
        end = nl;
    }
    (SharedString::from(body[..end].to_string()), body.len() - end)
}

#[derive(Default)]
pub struct EmailViewer {
    view: Option<Entity<EmailView>>,
}

/// The message, read on a background thread: up to 32 MB read and parsed on the window's thread held the window still (a
/// 31 MB text took 0.4 s to parse, more to read from a slow drive; plan item 3, docs/hardening-plan.th.md). "Opening…"
/// shows until it is ready.
struct EmailView {
    /// None while the file is being read.
    mail: Option<Result<Mail, String>>,
    /// The text drawn (see [`shown`]) and how much of the message is left out of it.
    text: (SharedString, usize),
    /// The text of a message with Hebrew, Arabic or Persian in it, as a Markdown view (see [`plain_as_markdown`]).
    body: Option<Entity<TextViewState>>,
}

/// Reads and parses the message, and its text as Markdown when it is to be drawn right to left. Blocking: off the UI thread.
fn load(path: &std::path::Path) -> (Result<Mail, String>, Option<String>) {
    use std::io::Read;
    let mut buf = Vec::new();
    let mail = match std::fs::File::open(path).and_then(|file| file.take(READ_MAX).read_to_end(&mut buf)) {
        Ok(_) => parse(&buf).ok_or_else(|| t!("E-posta okunamadı").to_string()),
        Err(e) => Err(e.to_string()),
    };
    // (up to 2 MB, as the Markdown view reads)
    let md = mail.as_ref().ok().filter(|m| m.body.len() <= 2 << 20 && crate::rtl::has_rtl(&m.body)).map(|m| plain_as_markdown(&m.body));
    (mail, md)
}

/// Plain text as Markdown that reads as the same text: every ASCII punctuation mark escaped (so none starts a list, a heading
/// or a link), the spaces a line starts with kept (Markdown would drop them or make a code block), every line break kept;
/// blank lines still part paragraphs.
///
/// WHY: a message's text is drawn by the toolkit's selectable text, which lays a Hebrew paragraph out left to right and wraps
/// it by the drawn order: most of a long Hebrew line was lost. The Markdown view draws right-to-left paragraphs with
/// `rtl_markdown`, so a message with such text is shown there.
pub(crate) fn plain_as_markdown(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 8);
    let lines: Vec<&str> = text.lines().collect();
    for (k, line) in lines.iter().enumerate() {
        let body = line.trim();
        // (a no-break space for each space or tab the line starts with: Markdown does not count those as indentation)
        if !body.is_empty() {
            out.extend(std::iter::repeat_n('\u{a0}', line.len() - line.trim_start().len()));
        }
        for c in body.chars() {
            if c.is_ascii_punctuation() {
                out.push('\\');
            }
            out.push(c);
        }
        // a line followed by another of its paragraph ends in a hard break (a backslash), not in a space
        if !body.is_empty() && lines.get(k + 1).is_some_and(|l| !l.trim().is_empty()) {
            out.push('\\');
        }
        out.push('\n');
    }
    out
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Mail {
    pub subject: String,
    pub from: String,
    pub to: String,
    pub date: String,
    pub body: String,
    /// (name, size in bytes)
    pub attachments: Vec<(String, usize)>,
}

fn addresses(a: Option<mail_parser::AddressList>) -> String {
    let Some(a) = a else { return String::new() };
    a.mailboxes()
        .map(|x| match (x.name(), x.address()) {
            (Some(n), Some(e)) if !n.is_empty() => format!("{n} <{e}>"),
            (_, Some(e)) => e.to_string(),
            (Some(n), None) => n.to_string(),
            _ => String::new(),
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn parse(bytes: &[u8]) -> Option<Mail> {
    let m = mail_parser::MessageParser::default().parse(bytes)?;
    let date = m.date().map(|d| {
        let ms = d.to_timestamp() * 1000;
        rf_core::format::datetime_full(ms)
    });
    Some(Mail {
        subject: m.subject().unwrap_or_default().to_string(),
        from: addresses(m.from()),
        to: addresses(m.to()),
        date: date.unwrap_or_default(),
        body: m.body_text(0).map(|b| b.trim().to_string()).unwrap_or_default(),
        attachments: m.attachments().map(|a| (a.attachment_name().unwrap_or("?").to_string(), a.decoded_len())).collect(),
    })
}

impl Viewer for EmailViewer {
    fn name(&self) -> &'static str {
        "email"
    }
    fn priority(&self) -> i32 {
        -4
    }
    fn can_handle(&self, f: &Probe) -> bool {
        f.is_file() && f.ext == "eml"
    }
    fn prepare(&mut self, f: &Probe, cx: &mut App) -> Prepared {
        let path = f.path.clone();
        self.view = Some(cx.new(|cx| {
            let task = cx.background_spawn(async move { load(&path) });
            cx.spawn(async move |this, cx| {
                let (mail, md) = task.await;
                let _ = this.update(cx, |v: &mut EmailView, cx| {
                    v.body = md.map(|md| cx.new(|cx| TextViewState::markdown(&md, cx)));
                    if let Ok(m) = &mail {
                        v.text = shown(&m.body);
                    }
                    v.mail = Some(mail);
                    cx.notify();
                });
            })
            .detach();
            EmailView { mail: None, text: Default::default(), body: None }
        }));
        Prepared::new((860.0, 760.0), super::file_name(&f.path))
    }
    fn render(&mut self, _window: &mut Window, _cx: &mut App) -> AnyElement {
        self.view.as_ref().map_or_else(|| div().into_any_element(), |v| v.clone().into_any_element())
    }
    fn on_key(&mut self, key: &str, mods: &Modifiers, _window: &mut Window, cx: &mut App) -> bool {
        let body = self.view.as_ref().and_then(|v| v.read(cx).body.clone());
        super::markdown::select_all_key(body.as_ref(), key, mods, cx)
    }
    fn cleanup(&mut self) {
        self.view = None;
    }
}

impl Render for EmailView {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let p = crate::theme::Palette::for_window(window);
        let m = match &self.mail {
            Some(Ok(m)) => m,
            Some(Err(e)) => return div().size_full().p_4().text_color(p.danger).child(e.clone()).into_any_element(),
            None => return div().size_full().p_6().text_sm().text_color(p.text_secondary).child(t!("Açılıyor…")).into_any_element(),
        };
        // the subject, the addresses and the text can be selected and copied (an address to write to, a line to quote)
        let selectable = |id: &'static str, text: String| SelectableText::new(id, text);
        let field = |id: &'static str, label: &'static str, value: &str| {
            h_flex()
                .gap_3()
                .text_sm()
                .child(div().w(px(64.)).flex_shrink_0().text_color(p.text_tertiary).child(label))
                .child(div().min_w_0().text_color(p.text_secondary).child(selectable(id, value.to_string())))
        };
        let mut head = v_flex()
            .gap_1p5()
            .px_6()
            .pt_5()
            .pb_4()
            .border_b_1()
            .border_color(p.divider)
            .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(if m.subject.is_empty() {
                t!("(konu yok)").into_any_element()
            } else {
                selectable("dl-email-subject", m.subject.clone()).into_any_element()
            }))
            .child(div().h(px(4.)))
            .child(field("dl-email-from", t!("Kimden"), &m.from))
            .child(field("dl-email-to", t!("Kime"), &m.to));
        if !m.date.is_empty() {
            head = head.child(field("dl-email-date", t!("Tarih"), &m.date));
        }
        if !m.attachments.is_empty() {
            let mut chips = h_flex().gap_2().flex_wrap().pt_2();
            for (name, size) in &m.attachments {
                chips = chips.child(
                    h_flex()
                        .gap_2()
                        .px_3()
                        .py_1()
                        .rounded(crate::theme::RADIUS_SM)
                        .bg(p.hover)
                        .text_sm()
                        .child(div().text_color(p.text).child(name.clone()))
                        .child(div().text_color(p.text_tertiary).child(rf_core::format::size(*size as u64))),
                );
            }
            head = head.child(chips);
        }
        v_flex()
            .size_full()
            .bg(p.content_bg)
            .child(head)
            .child(
                div()
                    .id("dl-email-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_6()
                    .py_4()
                    .text_color(p.text)
                    .text_sm()
                    .line_height(px(22.))
                    .whitespace_normal()
                    .child(match &self.body {
                        Some(body) => TextView::new(body).selectable(true).markdown_extensions(super::rtl_markdown::extensions()).into_any_element(),
                        None => SelectableText::new("dl-email-text", self.text.0.clone()).into_any_element(),
                    })
                    .when(self.body.is_none() && self.text.1 > 0, |d| {
                        d.child(
                            div()
                                .pt_4()
                                .text_color(p.text_tertiary)
                                .child(format!("{} {}", rf_core::format::size(self.text.1 as u64), t!("daha var; tamamını okumak için iletiyi bir e-posta programında açın"))),
                        )
                    }),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{SHOWN_MAX, shown};

    #[test]
    fn a_short_message_is_shown_whole() {
        let (t, left) = shown("Hello\nworld");
        assert_eq!((t.as_ref(), left), ("Hello\nworld", 0));
    }

    #[test]
    fn a_long_message_is_cut_at_a_line_end() {
        let line = "abcdefghij çğü ".repeat(4) + "\n";
        let body = line.repeat(SHOWN_MAX / line.len() * 3);
        let (t, left) = shown(&body);
        assert!(t.len() <= SHOWN_MAX && t.len() > SHOWN_MAX / 2, "{}", t.len());
        assert!(body[t.len()..].starts_with('\n'), "not cut at a line end");
        assert_eq!(t.len() + left, body.len());
    }

    #[test]
    fn one_endless_line_is_cut_between_characters() {
        // two-byte characters all the way: SHOWN_MAX may fall inside one
        let body = "ç".repeat(SHOWN_MAX);
        let (t, left) = shown(&body);
        assert!(t.len() <= SHOWN_MAX && t.len() >= SHOWN_MAX - 1);
        assert_eq!(t.len() + left, body.len());
    }

    /// A mail's body goes to the Markdown view unchecked (`rf_convert::md_guard`): every sign is escaped, so even the texts that
    /// close the app as Markdown nest nothing and read safely (plan item 3, docs/hardening-plan.th.md).
    #[test]
    fn an_escaped_body_is_always_readable_markdown() {
        for bad in ["- ```\n1.".to_string(), ">".repeat(30_000), "1. ".repeat(10_000)] {
            let md = super::plain_as_markdown(&bad);
            assert_eq!(rf_convert::md_guard::nesting(&md), 0);
            assert!(rf_convert::md_guard::readable(&md), "{:?}", &bad[..10]);
        }
    }

    #[test]
    fn plain_text_reads_the_same_as_markdown() {
        let got = super::plain_as_markdown("שלום רות,\n\n# not a heading\n- a *b* [c](d)\n  indented\n   \nתודה,\nדני\n");
        assert_eq!(got, "שלום רות\\,\n\n\\# not a heading\\\n\\- a \\*b\\* \\[c\\]\\(d\\)\\\n\u{a0}\u{a0}indented\n\nתודה\\,\\\nדני\n");
    }

    #[test]
    fn parses_a_multipart_mail_with_an_attachment() {
        let raw = "From: =?UTF-8?Q?=C3=96zer_G=C3=BCzel?= <ozer@example.com>\r\n\
To: Ali <ali@example.com>, veli@example.com\r\n\
Subject: =?UTF-8?B?VGVzdCDDp8O2emfDvA==?=\r\n\
Date: Sun, 08 Nov 2026 10:30:00 +0300\r\n\
MIME-Version: 1.0\r\n\
Content-Type: multipart/mixed; boundary=\"b1\"\r\n\
\r\n\
--b1\r\n\
Content-Type: text/plain; charset=utf-8\r\n\
\r\n\
Merhaba, ekte rapor var.\r\n\
--b1\r\n\
Content-Type: application/pdf; name=\"rapor.pdf\"\r\n\
Content-Disposition: attachment; filename=\"rapor.pdf\"\r\n\
Content-Transfer-Encoding: base64\r\n\
\r\n\
JVBERi0xLjQK\r\n\
--b1--\r\n";
        let m = super::parse(raw.as_bytes()).expect("parses");
        assert_eq!(m.subject, "Test çözgü");
        assert_eq!(m.from, "Özer Güzel <ozer@example.com>");
        assert_eq!(m.to, "Ali <ali@example.com>, veli@example.com");
        assert!(m.body.starts_with("Merhaba, ekte rapor var."));
        assert_eq!(m.attachments, vec![("rapor.pdf".to_string(), 9)]);
        assert!(!m.date.is_empty());
    }
}
