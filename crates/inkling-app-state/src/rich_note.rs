//! A note edited as the page it reads as: headings, lists, quotes, code, bold, italic,
//! strikethrough and links, kept as Markdown.
//!
//! A note opens this way only when writing it back gives the same bytes, so opening and
//! editing one never rewrites what was not touched. Anything else is edited as Markdown.
//! Words are written as they were typed, without escaping.

use rune::{Block, Mark, MarkRange, TextEdit};

/// A longer note is edited as Markdown.
const MAX_BYTES: usize = 100_000;
/// Lists are not nested further than this.
const MAX_LEVEL: u8 = 3;

/// The open note as formatted text, beside the Markdown it stands for.
#[derive(Debug)]
pub struct RichNote {
    pub edit: TextEdit,
    markdown: String,
}

impl RichNote {
    /// `markdown` as formatted text, if nothing in it would be changed by editing it so.
    #[must_use]
    pub fn new(markdown: &str) -> Option<Self> {
        let edit = parse(markdown)?;
        (to_markdown(&edit) == markdown).then(|| Self {
            markdown: markdown.to_owned(),
            edit,
        })
    }

    /// The note as it is kept.
    #[must_use]
    pub fn markdown(&self) -> &str {
        &self.markdown
    }

    /// Takes in an edit and returns the note. Markdown that was just typed is formatted;
    /// what was pasted or brought back by undo is left as it is.
    pub fn changed(&mut self, typed: bool) -> &str {
        if typed {
            shortcut(&mut self.edit);
        }
        self.markdown = to_markdown(&self.edit);
        &self.markdown
    }
}

fn marks() -> [Mark; 5] {
    [
        Mark::Link(String::new()),
        Mark::Bold,
        Mark::Italic,
        Mark::Strike,
        Mark::Code,
    ]
}

fn parse(markdown: &str) -> Option<TextEdit> {
    if markdown.len() > MAX_BYTES || markdown.contains('\r') || markdown.contains("![") {
        return None;
    }
    let mut text = String::new();
    let mut ranges = Vec::new();
    let mut blocks = Vec::new();
    let mut lines = markdown.split('\n');
    let push_line = |text: &mut String, blocks: &mut Vec<Block>, block: Block| {
        if !blocks.is_empty() {
            text.push('\n');
        }
        blocks.push(block);
    };
    while let Some(line) = lines.next() {
        if line.starts_with("```") {
            // A fence that names a language could not be written back.
            if line.bytes().any(|b| b != b'`') {
                return None;
            }
            let mut held = 0;
            loop {
                let inner = lines.next()?;
                if inner == line {
                    break;
                }
                push_line(&mut text, &mut blocks, Block::Code);
                text.push_str(inner);
                held += 1;
            }
            if held == 0 {
                return None;
            }
            continue;
        }
        let (block, words) = block_of(line);
        push_line(&mut text, &mut blocks, block);
        if block != Block::Rule {
            inline(words, &mut text, &mut ranges);
        }
    }
    let headings = (1..=6).map(Block::Heading);
    let edit = TextEdit::from_parts(text, ranges, blocks)
        .allow_marks(marks())
        .allow_blocks(headings.chain([
            Block::Bullet(0),
            Block::Numbered(0),
            Block::Quote,
            Block::Code,
            Block::Rule,
        ]));
    Some(edit)
}

/// What kind of line `line` is, and its words.
fn block_of(line: &str) -> (Block, &str) {
    if line == "---" {
        return (Block::Rule, "");
    }
    let hashes = line.len() - line.trim_start_matches('#').len();
    if let (1..=6, Some(words)) = (hashes, line[hashes..].strip_prefix(' ')) {
        return (
            Block::Heading(u8::try_from(hashes).unwrap_or_default()),
            words,
        );
    }
    if line == ">" {
        return (Block::Quote, "");
    }
    if let Some(words) = line.strip_prefix("> ") {
        return (Block::Quote, words);
    }
    let item = line.trim_start_matches(' ');
    let indent = line.len() - item.len();
    let level = |width: usize| {
        u8::try_from(indent / width)
            .ok()
            .filter(|level| indent.is_multiple_of(width) && *level <= MAX_LEVEL)
    };
    if let (Some(words), Some(level)) = (item.strip_prefix("- "), level(2)) {
        return (Block::Bullet(level), words);
    }
    let digits = item.len() - item.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if let (1..=6, Some(words), Some(level)) = (digits, item[digits..].strip_prefix(". "), level(3))
    {
        return (Block::Numbered(level), words);
    }
    (Block::Paragraph, line)
}

/// Appends the words of `source` to `text`, with a range for each piece of formatting.
fn inline(source: &str, text: &mut String, ranges: &mut Vec<MarkRange>) {
    let mut at = 0;
    while let Some(c) = source[at..].chars().next() {
        let rest = &source[at..];
        if c == '\\' {
            let length = 1 + rest[1..].chars().next().map_or(0, char::len_utf8);
            text.push_str(&rest[..length]);
            at += length;
            continue;
        }
        if let Some((words, mark, length)) = opened(rest, source[..at].ends_with('*')) {
            let start = text.len();
            if mark == Mark::Code {
                text.push_str(words);
            } else {
                inline(words, text, ranges);
            }
            ranges.push(MarkRange::new(start..text.len(), mark));
            at += length;
            continue;
        }
        // A run of the same mark that opens nothing is only its characters.
        let length = if matches!(c, '*' | '~' | '`') {
            rest.len() - rest.trim_start_matches(c).len()
        } else {
            c.len_utf8()
        };
        text.push_str(&rest[..length]);
        at += length;
    }
}

/// The formatting `source` begins with: its words, its mark and how long it is.
fn opened(source: &str, after_star: bool) -> Option<(&str, Mark, usize)> {
    let spaced = |words: &str| {
        words.is_empty()
            || words.starts_with(char::is_whitespace)
            || words.ends_with(char::is_whitespace)
    };
    for (delimiter, mark) in [("**", Mark::Bold), ("~~", Mark::Strike)] {
        if let Some(rest) = source.strip_prefix(delimiter) {
            let end = rest.find(delimiter)?;
            let words = &rest[..end];
            return (!spaced(words)).then_some((words, mark, end + 4));
        }
    }
    if let Some(rest) = source.strip_prefix('`') {
        let end = rest.find('`')?;
        return (end > 0 && !rest.starts_with('`')).then(|| (&rest[..end], Mark::Code, end + 2));
    }
    if let Some(rest) = source.strip_prefix('*') {
        if after_star || rest.starts_with('*') {
            return None;
        }
        let end = rest.find('*')?;
        let words = &rest[..end];
        return (!spaced(words) && !rest[end + 1..].starts_with('*')).then_some((
            words,
            Mark::Italic,
            end + 2,
        ));
    }
    let rest = source.strip_prefix('[')?;
    let middle = rest.find("](")?;
    let words = &rest[..middle];
    let target = &rest[middle + 2..];
    let end = target.find(')')?;
    let address = &target[..end];
    (!words.is_empty() && !words.contains('[') && is_address(address)).then(|| {
        (
            words,
            Mark::Link(address.to_owned()),
            1 + middle + 2 + end + 1,
        )
    })
}

fn is_address(address: &str) -> bool {
    !address.is_empty() && !address.contains(|c: char| c.is_whitespace() || c == '(')
}

/// The note as Markdown.
fn to_markdown(edit: &TextEdit) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut code: Vec<&str> = Vec::new();
    let mut numbers = [0_usize; MAX_LEVEL as usize + 1];
    let mut start = 0;
    for (index, line) in edit.text.split('\n').enumerate() {
        let span = start..start + line.len();
        start = span.end + 1;
        let block = edit.blocks().get(index).copied().unwrap_or_default();
        if block == Block::Code {
            code.push(line);
            continue;
        }
        fence(&mut code, &mut out);
        let soft = u32::try_from(index).is_ok_and(|index| edit.soft_breaks().contains(&index));
        let words = || formatted(edit, span.clone());
        let written = match block {
            Block::Paragraph | Block::Code => words(),
            Block::Rule => "---".to_owned(),
            Block::Heading(level) => format!("{} {}", "#".repeat(level.into()), words()),
            Block::Quote if line.is_empty() => ">".to_owned(),
            Block::Quote => format!("> {}", words()),
            Block::Bullet(level) => {
                let level = usize::from(level.min(MAX_LEVEL));
                numbers[level..].fill(0);
                let mark = if soft { "  " } else { "- " };
                format!("{}{mark}{}", "  ".repeat(level), words())
            }
            Block::Numbered(level) => {
                let level = usize::from(level.min(MAX_LEVEL));
                numbers[level + 1..].fill(0);
                let mark = if soft {
                    "   ".to_owned()
                } else {
                    numbers[level] += 1;
                    format!("{}. ", numbers[level])
                };
                format!("{}{mark}{}", "   ".repeat(level), words())
            }
        };
        if !block.is_list() {
            numbers.fill(0);
        }
        out.push(written);
    }
    fence(&mut code, &mut out);
    out.join("\n")
}

/// Writes the lines of a code block, fenced by more backticks than any of them holds.
fn fence(code: &mut Vec<&str>, out: &mut Vec<String>) {
    if code.is_empty() {
        return;
    }
    let longest = code
        .iter()
        .flat_map(|line| line.split(|c| c != '`').map(str::len))
        .max()
        .unwrap_or_default();
    let fence = "`".repeat(longest.max(2) + 1);
    out.push(fence.clone());
    out.extend(code.drain(..).map(str::to_owned));
    out.push(fence);
}

/// The words in `line` of the text with their formatting written around them.
fn formatted(edit: &TextEdit, line: std::ops::Range<usize>) -> String {
    let order = |mark: &Mark| marks().iter().position(|m| m.same_kind(mark));
    // Each mark within this line, without the spaces at its ends.
    let mut spans: Vec<(usize, usize, usize, &Mark)> = edit
        .marks()
        .iter()
        .filter_map(|range| {
            let start = range.start.max(line.start);
            let end = range.end.min(line.end);
            let words = edit.text.get(start..end)?;
            let start = start + words.len() - words.trim_start().len();
            let end = start + words.trim().len();
            (start < end).then_some((start, end, order(&range.mark)?, &range.mark))
        })
        .collect();
    // Outermost first: the one that starts first, then ends last.
    spans.sort_by_key(|&(start, end, order, _)| (start, usize::MAX - end, order));
    let mut edges: Vec<usize> = spans.iter().flat_map(|s| [s.0, s.1]).collect();
    edges.extend([line.start, line.end]);
    edges.sort_unstable();
    edges.dedup();

    let mut out = String::new();
    let mut open: Vec<(usize, &Mark)> = Vec::new();
    let mut waiting = spans.into_iter().peekable();
    for (at, &edge) in edges.iter().enumerate() {
        // Close what ends here, and whatever was opened inside it, to be opened again.
        let mut again = Vec::new();
        if let Some(first) = open.iter().position(|&(end, _)| end <= edge) {
            while open.len() > first {
                let Some((end, mark)) = open.pop() else { break };
                out.push_str(&closing(mark));
                if end > edge {
                    again.push((end, mark));
                }
            }
        }
        while let Some((_, end, _, mark)) = waiting.next_if(|span| span.0 == edge) {
            again.push((end, mark));
        }
        again.sort_by_key(|&(end, _)| usize::MAX - end);
        for (end, mark) in again {
            out.push_str(opening(mark));
            open.push((end, mark));
        }
        if let Some(&next) = edges.get(at + 1) {
            out.push_str(&edit.text[edge..next]);
        }
    }
    out
}

fn opening(mark: &Mark) -> &'static str {
    match mark {
        Mark::Link(_) => "[",
        Mark::Bold => "**",
        Mark::Italic => "*",
        Mark::Strike => "~~",
        Mark::Code => "`",
        _ => "",
    }
}

fn closing(mark: &Mark) -> String {
    match mark {
        Mark::Link(address) => format!("]({address})"),
        _ => opening(mark).to_owned(),
    }
}

/// Turns the Markdown that was just finished at the caret into what it stands for.
fn shortcut(edit: &mut TextEdit) {
    let caret = edit.focus;
    if edit.anchor != caret || !edit.text.is_char_boundary(caret) {
        return;
    }
    let start = edit.text[..caret].rfind('\n').map_or(0, |at| at + 1);
    let index = edit.text[..start].matches('\n').count();
    let block = edit.blocks().get(index).copied().unwrap_or_default();
    if block == Block::Code {
        return;
    }
    let typed = edit.text[start..caret].to_owned();
    if block == Block::Paragraph && typed.ends_with(' ') {
        let (kind, words) = block_of(&typed);
        // A list starts at one, so another number stays the words that were typed.
        let renumbered = matches!(kind, Block::Numbered(_)) && typed.trim_start() != "1. ";
        if kind != Block::Paragraph && words.is_empty() && !renumbered {
            edit.set_selection(start, caret);
            edit.insert("");
            edit.set_block(kind);
            return;
        }
    }
    let Some((opened_at, opening, closing, mark)) = closed(&typed) else {
        return;
    };
    let opened_at = start + opened_at;
    edit.set_selection(caret - closing, caret);
    edit.insert("");
    edit.set_selection(opened_at, opened_at + opening);
    edit.insert("");
    let end = caret - closing - opening;
    edit.set_selection(opened_at, end);
    edit.set_mark(mark.clone());
    edit.set_caret(end);
    // What is typed next is outside the formatting.
    if edit.has_mark(&mark) {
        edit.toggle_mark(mark);
    }
}

/// The formatting `typed` ends by closing: where it opens, how long its two ends are and
/// its mark.
fn closed(typed: &str) -> Option<(usize, usize, usize, Mark)> {
    // Where the formatting that ends `typed` could begin, latest first.
    typed
        .char_indices()
        .rev()
        .filter(|&(_, c)| matches!(c, '*' | '~' | '`' | '['))
        .filter(|&(at, _)| !typed[..at].ends_with(['\\', '!']))
        .find_map(|(at, _)| {
            let (words, mark, length) = opened(&typed[at..], typed[..at].ends_with('*'))?;
            if at + length != typed.len() || typed[..at].ends_with('`') {
                return None;
            }
            let opening = match &mark {
                Mark::Bold | Mark::Strike => 2,
                _ => 1,
            };
            Some((at, opening, length - opening - words.len(), mark))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(start: &str, keys: &str) -> String {
        let mut note = RichNote::new(start).expect("rich");
        for key in keys.chars() {
            note.edit.insert(key.encode_utf8(&mut [0; 4]));
            note.changed(true);
        }
        note.markdown().to_owned()
    }

    #[test]
    fn formats_what_it_can_write_back_exactly() {
        let note = "# Joinery\n\nTung **oil**, then *wax* and ~~varnish~~ `v2`.\n\
                    - one\n  - two [see](https://example.org/a)\n- [ ] sand\n\n\
                    1. first\n2. second\n> quoted\n>\n---\n```\nlet a = **1**;\n```\n";
        let rich = RichNote::new(note).expect("rich");
        assert_eq!(
            rich.edit.text,
            "Joinery\n\nTung oil, then wax and varnish v2.\none\ntwo see\n[ ] sand\n\n\
             first\nsecond\nquoted\n\n\nlet a = **1**;\n"
        );
        assert_eq!(rich.edit.blocks()[0], Block::Heading(1));
        assert_eq!(rich.edit.blocks()[4], Block::Bullet(1));
        for plain in [
            "",
            "a * b and 2*3, snake_case, [x] and 100% <b>",
            "| a | b |\n| - | - |",
            "**a *b* c**",
            "\\*not\\*",
        ] {
            assert!(RichNote::new(plain).is_some(), "{plain}");
        }
    }

    #[test]
    fn leaves_what_it_would_rewrite_to_the_markdown_editor() {
        for note in [
            "![photo](a.png)",
            "```rust\nfn a() {}\n```",
            "```\nnever closed",
            "3. third",
            "a\r\nb",
        ] {
            assert!(RichNote::new(note).is_none(), "{note}");
        }
    }

    #[test]
    fn an_edit_keeps_everything_it_did_not_touch() {
        let start = "## Plan\n* star\n\n_under_ and **bold**\n";
        assert_eq!(typed(start, "more"), format!("{start}more"));
    }

    #[test]
    fn formats_markdown_as_it_is_typed() {
        for (keys, block) in [
            ("# T", Block::Heading(1)),
            ("- T", Block::Bullet(0)),
            ("1. T", Block::Numbered(0)),
            ("> T", Block::Quote),
        ] {
            let mut note = RichNote::new("").expect("rich");
            for key in keys.chars() {
                note.edit.insert(key.encode_utf8(&mut [0; 4]));
                note.changed(true);
            }
            assert_eq!(note.edit.text, "T", "{keys}");
            assert_eq!(note.edit.blocks()[0], block, "{keys}");
            assert_eq!(note.markdown(), keys);
        }
        for words in [
            "**a** b",
            "*a* b",
            "~~a~~ b",
            "`a` b",
            "[a](https://e.org) b",
        ] {
            let mut note = RichNote::new("").expect("rich");
            for key in words.chars() {
                note.edit.insert(key.encode_utf8(&mut [0; 4]));
                note.changed(true);
            }
            assert_eq!(note.edit.text, "a b", "{words}");
            assert_eq!(note.markdown(), words);
        }
        assert_eq!(typed("", "2*3*4 and a_b"), "2*3*4 and a_b");
        assert_eq!(typed("", "1984. A year"), "1984. A year");
    }
}
