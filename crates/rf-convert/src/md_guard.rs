//! Whether a Markdown text can be handed to the interface's Markdown view, which reads it with the `markdown` crate
//! (`to_mdast`, GitHub's syntax and math) on a background task of the window.
//!
//! WHY: that reading ends the whole program on texts anyone can write (plan item 3, docs/hardening-plan.th.md). Measured with
//! markdown 1.0.0 on a 2 MB stack, as a thread has: `"- ```\n1."` (a list item with an unclosed fence before a numbered list)
//! panics ("mismatched ... ListUnordered / ListOrdered"), and a panic in a window's task is not caught; 30,000 `>` or 10,000 `1. `
//! in a row (30 KB) overflow the stack, which nothing catches; a list nested 3,000 deep reads for more than 20 seconds. The view is
//! the toolkit's, so the text is checked before it gets there, and one that fails is shown as plain text in a code block
//! ([`as_code_block`]): the view still opens, and nothing nests in a code block.

/// The deepest nesting of quotes and list items a text may open: far beyond any real document (one of ten is rare), far below the
/// 10,000 that overflowed.
pub const MAX_NESTING: usize = 100;

/// The stack the check reads the text on: large enough that the check itself cannot overflow on what [`MAX_NESTING`] lets through.
const CHECK_STACK: usize = 16 << 20;

/// How deep the quotes (`>`) and list items (`-`, `*`, `+`, `1.`, `1)`) of the deepest line go, counting two spaces of indentation as
/// one level (how a nested list is written). Lines inside a fenced code block are not counted: nothing nests there.
pub fn nesting(md: &str) -> usize {
    // the open fence: its sign and length (a block is closed by the same sign, at least as many times)
    let mut fence: Option<(char, usize)> = None;
    let mut deepest = 0;
    for line in md.lines() {
        let t = line.trim_start_matches(' ');
        let sign = t.chars().next().filter(|c| matches!(c, '`' | '~'));
        let run = sign.map_or(0, |s| t.len() - t.trim_start_matches(s).len());
        match (fence, sign) {
            (Some((open, len)), Some(s)) if s == open && run >= len && t[run..].trim().is_empty() => fence = None,
            (Some(_), _) => {}
            // (a backtick fence's info may hold no backtick: such a line is no fence, and what follows is read as Markdown)
            (None, Some(s)) if run >= 3 && line.len() - t.len() <= 3 && !(s == '`' && t[run..].contains('`')) => fence = Some((s, run)),
            (None, _) => deepest = deepest.max(line_nesting(line)),
        }
    }
    deepest
}

fn line_nesting(line: &str) -> usize {
    let mut depth = 0;
    let mut rest = line;
    loop {
        let trimmed = rest.trim_start_matches([' ', '\t']);
        let indent = rest.len() - trimmed.len();
        depth += indent / 2;
        rest = trimmed;
        if let Some(r) = rest.strip_prefix('>') {
            depth += 1;
            rest = r;
            continue;
        }
        if let Some(r) = rest.strip_prefix(['-', '*', '+']).filter(|r| r.is_empty() || r.starts_with([' ', '\t'])) {
            depth += 1;
            rest = r;
            continue;
        }
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if (1..=9).contains(&digits) {
            if let Some(r) = rest[digits..].strip_prefix(['.', ')']).filter(|r| r.is_empty() || r.starts_with([' ', '\t'])) {
                depth += 1;
                rest = r;
                continue;
            }
        }
        return depth;
    }
}

/// Whether the Markdown view can read `md` without ending the program: not nested past [`MAX_NESTING`], and read once here, with
/// the view's options, on a thread of its own without a panic.
///
/// A panic of that reading still goes through the program's panic hook (`crash.log`) before it is caught here.
pub fn readable(md: &str) -> bool {
    if nesting(md) > MAX_NESTING {
        return false;
    }
    let text = md.to_string();
    std::thread::Builder::new()
        .name("markdown check".into())
        .stack_size(CHECK_STACK)
        .spawn(move || {
            // the options of the view (gpui-base's `MarkdownExtensions::parse_options` without front matter or MDX)
            let mut options = markdown::ParseOptions::gfm();
            options.constructs.math_text = true;
            options.constructs.math_flow = true;
            let _ = markdown::to_mdast(&text, &options);
        })
        // (a panic ends this thread only, and comes back here as an error)
        .is_ok_and(|t| t.join().is_ok())
}

/// `md` as it is when the Markdown view can read it ([`readable`]), else as plain text in a code block.
pub fn for_view(md: String) -> String {
    if readable(&md) { md } else { as_code_block(&md) }
}

/// `text` shown as it is: a fenced code block whose fence is longer than any run of backticks in the text, so nothing in it closes
/// the block or is read as Markdown.
pub fn as_code_block(text: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for c in text.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let fence = "`".repeat(longest.max(2) + 1);
    format!("{fence}text\n{text}\n{fence}\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nesting_counts_quotes_list_items_and_indentation() {
        assert_eq!(nesting("plain\n\n# heading"), 0);
        assert_eq!(nesting("> quote\n> > inner"), 2);
        assert_eq!(nesting("- a\n  - b\n    - c"), 3);
        assert_eq!(nesting("1. one\n2) two"), 1);
        assert_eq!(nesting("> - 1. deep"), 3);
        // not list markers: no space after the sign, or more than nine digits (CommonMark's limit)
        assert_eq!(nesting("-not a list\n*emphasis*\n1.5 litres"), 0);
        assert_eq!(nesting("1234567890. too many digits"), 0);
        assert_eq!(nesting(&">".repeat(30_000)), 30_000);
        assert_eq!(nesting(&"1. ".repeat(10_000)), 10_000);
        // inside a fenced code block nothing counts, until the block is closed by the same sign, at least as long
        assert_eq!(nesting("```\n> > >\n```\n> one"), 1);
        assert_eq!(nesting("````\n```\n> > >\n````"), 0);
        assert_eq!(nesting("~~~\n```\n> > >"), 0);
        assert_eq!(nesting("``` a`b\n> > >"), 3, "not a fence: the quotes after it count");
    }

    /// Each text that ended the program in the measurements above is refused, and comes out as a code block the view can read.
    #[test]
    fn what_ended_the_program_is_refused_and_shown_as_code() {
        let nested_list: String = (0..3_000).map(|i| format!("{}- a\n", "  ".repeat(i))).collect();
        for bad in ["- ```\n1.".to_string(), ">".repeat(30_000), "1. ".repeat(10_000), nested_list] {
            assert!(!readable(&bad), "{:?}", &bad[..bad.len().min(20)]);
            let shown = for_view(bad.clone());
            assert!(shown.starts_with("```") && shown.contains(&bad[..bad.len().min(20)]));
            assert!(readable(&shown), "the code block of {:?} is readable", &bad[..bad.len().min(20)]);
        }
    }

    #[test]
    fn ordinary_markdown_is_left_as_it_is() {
        let md = "# Title\n\n> [!NOTE]\n> quoted\n\n- a\n  - b\n    1. c\n\n| x | y |\n|---|---|\n| 1 | 2 |\n\n```rust\nfn main() {}\n```\n\n$x^2$\n";
        assert!(readable(md));
        assert_eq!(for_view(md.to_string()), md);
    }

    #[test]
    fn a_code_block_fence_is_longer_than_the_backticks_inside() {
        assert_eq!(as_code_block("a"), "```text\na\n```\n");
        assert_eq!(as_code_block("x ````` y"), "``````text\nx ````` y\n``````\n");
    }
}
