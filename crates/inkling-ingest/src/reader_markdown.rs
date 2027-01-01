//! A saved article's sanitized HTML as Markdown, which the reader draws with its paragraphs,
//! headings, lists, quotes, code, tables, links, footnotes and the pictures the library keeps.
//! An embedded video is a link to it.

use std::collections::HashMap;
use std::sync::LazyLock;

use scraper::{ElementRef, Html, Selector};

use crate::providers::is_allowed_embed_url;

/// Past this depth a page's markup is read as words alone.
const MAX_DEPTH: usize = 48;
/// Lists and quotes are not indented further than this.
const MAX_NESTING: usize = 6;

/// Where each of a page's pictures is kept, by the address the page gives it.
type Pictures = HashMap<String, String>;

/// For words that show no picture, such as a heading's.
static NO_PICTURES: LazyLock<Pictures> = LazyLock::new(Pictures::new);

/// The addresses of the pictures `html` shows, in its order and without repeats.
#[must_use]
pub fn article_image_urls(html: &str) -> Vec<String> {
    let Ok(images) = Selector::parse("img[src]") else {
        return Vec::new();
    };
    let mut urls: Vec<String> = Vec::new();
    for image in Html::parse_fragment(html).select(&images) {
        if let Some(url) = image.value().attr("src").and_then(web_address)
            && !urls.contains(&url)
        {
            urls.push(url);
        }
    }
    urls
}

/// `html` as Markdown, if `body` still holds the words it was saved with. A body that has
/// since been rewritten is what the reader should show. `pictures` holds where the library
/// keeps a picture, by its address; the others are left out.
#[must_use]
pub fn formatted_article(html: &str, body: &str, pictures: &Pictures) -> Option<String> {
    let fragment = Html::parse_fragment(html);
    let letters = |text: &str| {
        text.chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
    };
    let saved: String = fragment.root_element().text().collect();
    if letters(&saved) != letters(body) {
        return None;
    }
    let pictures: Pictures = pictures
        .iter()
        .filter_map(|(url, path)| Some((web_address(url)?, path.clone())))
        .collect();
    let markdown = blocks(fragment.root_element(), 0, 0, &pictures).join("\n\n");
    (!markdown.is_empty()).then_some(markdown)
}

/// The blocks `element` holds. Words and inline elements between blocks make paragraphs.
fn blocks(
    element: ElementRef<'_>,
    depth: usize,
    nesting: usize,
    pictures: &Pictures,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = Line::new(pictures);
    gather(element, depth, nesting, &mut line, &mut out);
    line.end(&mut out);
    out
}

fn gather(
    element: ElementRef<'_>,
    depth: usize,
    nesting: usize,
    line: &mut Line,
    out: &mut Vec<String>,
) {
    if depth > MAX_DEPTH {
        element.text().for_each(|text| line.words(text));
        return;
    }
    for child in element.children() {
        if let Some(text) = child.value().as_text() {
            line.words(text);
            continue;
        }
        let Some(child) = ElementRef::wrap(child) else {
            continue;
        };
        let name = child.value().name();
        match name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                line.end(out);
                let level = usize::from(name.as_bytes()[1] - b'0');
                let title = one_line(child, depth);
                if !title.is_empty() {
                    out.push(format!("{} {title}", "#".repeat(level)));
                }
            }
            "ul" | "ol" if nesting < MAX_NESTING => {
                line.end(out);
                out.extend(list(child, depth, nesting, name == "ol", line.pictures));
            }
            "blockquote" if nesting < MAX_NESTING => {
                line.end(out);
                let quoted = blocks(child, depth + 1, nesting + 1, line.pictures).join("\n\n");
                if !quoted.is_empty() {
                    out.push(prefixed(&quoted, "> ", "> "));
                }
            }
            "pre" => {
                line.end(out);
                out.extend(fenced(&child.text().collect::<String>()));
            }
            "table" => {
                line.end(out);
                match table(child, depth) {
                    Some(table) => out.push(table),
                    // A table used only to lay the page out.
                    None => out.extend(blocks(child, depth + 1, nesting, line.pictures)),
                }
            }
            "hr" => {
                line.end(out);
                out.push("---".to_owned());
            }
            "br" => line.hard_break(),
            "p" | "div" | "section" | "article" | "main" | "header" | "footer" | "aside"
            | "figure" | "figcaption" | "li" | "dl" | "dt" | "dd" | "tr" | "ul" | "ol"
            | "blockquote" | "details" | "summary" => {
                line.end(out);
                gather(child, depth + 1, nesting, line, out);
                line.end(out);
            }
            "strong" | "b" => wrapped(child, depth, nesting, line, out, "**"),
            "em" | "i" => wrapped(child, depth, nesting, line, out, "*"),
            "code" | "kbd" | "samp" => line.code(&child.text().collect::<String>()),
            "sup" => match footnote_number(child) {
                Some(number) => line.markup(&number, child),
                None => gather(child, depth + 1, nesting, line, out),
            },
            // The way back from a footnote, which the reader cannot follow.
            "a" if is_way_back(child) => {}
            "a" if footnote_number(child).is_some() => {
                line.markup(&footnote_number(child).unwrap_or_default(), child);
            }
            // The reader cannot play an embedded video, so it links to it.
            "iframe" => {
                if let Some(link) = embed_link(child) {
                    line.end(out);
                    out.push(link);
                }
            }
            "a" => {
                let target = child.value().attr("href").and_then(web_address);
                let label = one_line(child, depth);
                let pictured = child
                    .descendants()
                    .filter_map(ElementRef::wrap)
                    .any(|inner| line.kept(inner).is_some());
                match target {
                    // A picture in a link is shown as a picture.
                    Some(target) if !label.is_empty() && !pictured => {
                        line.markup(&format!("[{label}](<{target}>)"), child);
                    }
                    _ => gather(child, depth + 1, nesting, line, out),
                }
            }
            "img" => {
                if let Some(path) = line.kept(child) {
                    let mut alt = Line::new(&NO_PICTURES);
                    alt.words(child.value().attr("alt").unwrap_or_default());
                    line.end(out);
                    out.push(format!("![{}](<{path}>)", alt.text));
                }
            }
            "script" | "style" | "template" | "noscript" => {}
            _ => gather(child, depth + 1, nesting, line, out),
        }
    }
}

/// The part of the address after `#`, for a link that has one.
fn fragment_of(link: ElementRef<'_>) -> Option<&str> {
    Some(link.value().attr("href")?.split_once('#')?.1)
}

/// The raised number of a footnote, when `element` is one that links to its note.
fn footnote_number(element: ElementRef<'_>) -> Option<String> {
    let name = element.value().name();
    let other = if name == "sup" { "a" } else { "sup" };
    let inner = element
        .descendants()
        .skip(1)
        .filter_map(ElementRef::wrap)
        .find(|inner| inner.value().name() == other)?;
    let link = if name == "a" { element } else { inner };
    let fragment = fragment_of(link)?.to_ascii_lowercase();
    if !["fn", "note", "cite", "ref"]
        .iter()
        .any(|part| fragment.contains(part))
    {
        return None;
    }
    let words: String = element.text().collect();
    if inner.text().collect::<String>().trim() != words.trim() {
        return None;
    }
    let number = words.trim().trim_start_matches('[').trim_end_matches(']');
    if number.is_empty() || number.len() > 4 {
        return None;
    }
    number
        .chars()
        .map(|digit| {
            let at = usize::try_from(digit.to_digit(10)?).ok()?;
            "\u{2070}\u{b9}\u{b2}\u{b3}\u{2074}\u{2075}\u{2076}\u{2077}\u{2078}\u{2079}"
                .chars()
                .nth(at)
        })
        .collect()
}

/// Whether `link` is the arrow or caret that leads from a footnote back to the text.
fn is_way_back(link: ElementRef<'_>) -> bool {
    let words: String = link.text().collect();
    fragment_of(link).is_some()
        && matches!(
            words.trim().trim_end_matches('\u{fe0e}'),
            "\u{21a9}" | "\u{2191}" | "^"
        )
}

/// A link to what `frame` embeds, on the site it comes from.
fn embed_link(frame: ElementRef<'_>) -> Option<String> {
    let source = frame.value().attr("src")?;
    if !is_allowed_embed_url(source) {
        return None;
    }
    let url = url::Url::parse(source.trim()).ok()?;
    let host = url.host_str()?;
    let mut path = url.path_segments()?;
    let (first, id) = (path.next(), path.next().filter(|id| !id.is_empty()));
    let (mut words, address) = match (first, id) {
        (Some("embed"), Some(id)) if host.contains("youtube") && id != "videoseries" => (
            "Watch on YouTube".to_owned(),
            format!("https://www.youtube.com/watch?v={id}"),
        ),
        (Some("video"), Some(id)) if host == "player.vimeo.com" => (
            "Watch on Vimeo".to_owned(),
            format!("https://vimeo.com/{id}"),
        ),
        _ => (
            format!("Open what is embedded from {host}"),
            url.to_string(),
        ),
    };
    let mut title = Line::new(&NO_PICTURES);
    title.words(frame.value().attr("title").unwrap_or_default());
    let title = title.text.trim();
    if !title.is_empty() {
        words = format!("{words}: {title}");
    }
    Some(format!("[{words}](<{address}>)"))
}

/// The words of `element` as one line of Markdown, for a heading, a link or a table cell.
fn one_line(element: ElementRef<'_>, depth: usize) -> String {
    let parts = blocks(element, depth + 1, MAX_NESTING, &NO_PICTURES);
    parts.join(" ").replace("\\\n", " ").replace('\n', " ")
}

/// Puts `mark` on both sides of what `element` holds. Markdown wants the marks against the
/// words, so the spaces around them go outside.
fn wrapped(
    element: ElementRef<'_>,
    depth: usize,
    nesting: usize,
    line: &mut Line,
    out: &mut Vec<String>,
    mark: &str,
) {
    let holds_blocks = element
        .descendants()
        .filter_map(ElementRef::wrap)
        .any(|inner| {
            matches!(
                inner.value().name(),
                "p" | "div" | "ul" | "ol" | "pre" | "table" | "blockquote" | "br" | "a" | "img"
            )
        });
    let words: String = element.text().collect();
    let inner = words.trim();
    let punctuation =
        |c: Option<char>| c.is_some_and(|c| !c.is_alphanumeric() && !c.is_whitespace());
    let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let before = if words.starts_with(char::is_whitespace) {
        Some(' ')
    } else {
        line.text.chars().next_back()
    };
    let after = if words.ends_with(char::is_whitespace) {
        Some(' ')
    } else {
        next_character(element)
    };
    // Marks between a letter and punctuation would be shown as they are written.
    let shown_as_written = (letter(before) && punctuation(inner.chars().next()))
        || (punctuation(inner.chars().next_back()) && letter(after));
    if holds_blocks || inner.is_empty() || line.marks.contains(&mark.len()) || shown_as_written {
        gather(element, depth + 1, nesting, line, out);
        return;
    }
    if words.starts_with(char::is_whitespace) {
        line.space = true;
    }
    line.open(mark);
    line.marks.push(mark.len());
    gather(element, depth + 1, nesting, line, out);
    line.marks.pop();
    let spaced = std::mem::take(&mut line.space);
    line.text.push_str(mark);
    line.space = spaced || words.ends_with(char::is_whitespace);
}

fn next_character(element: ElementRef<'_>) -> Option<char> {
    element.next_siblings().find_map(|sibling| {
        if let Some(text) = sibling.value().as_text() {
            text.chars().next()
        } else {
            ElementRef::wrap(sibling)?
                .text()
                .find_map(|text| text.chars().next())
        }
    })
}

fn list(
    element: ElementRef<'_>,
    depth: usize,
    nesting: usize,
    ordered: bool,
    pictures: &Pictures,
) -> Option<String> {
    let start: u64 = element
        .value()
        .attr("start")
        .and_then(|start| start.parse().ok())
        .filter(|start| *start < 1_000_000)
        .unwrap_or(1);
    let items: Vec<String> = element
        .children()
        .filter_map(ElementRef::wrap)
        .map(|item| blocks(item, depth + 1, nesting + 1, pictures).join("\n\n"))
        .filter(|item| !item.is_empty())
        .zip(start..)
        .map(|(item, number)| {
            let mark = if ordered {
                format!("{number}. ")
            } else {
                "- ".to_owned()
            };
            prefixed(&item, &mark, &" ".repeat(mark.len()))
        })
        .collect();
    (!items.is_empty()).then(|| items.join("\n"))
}

/// `text` with `first` before its first line and `rest` before the others.
fn prefixed(text: &str, first: &str, rest: &str) -> String {
    text.split('\n')
        .enumerate()
        .map(|(at, line)| format!("{}{line}", if at == 0 { first } else { rest }))
        .collect::<Vec<_>>()
        .join("\n")
}

fn fenced(code: &str) -> Option<String> {
    let code = code.trim_matches('\n');
    if code.trim().is_empty() {
        return None;
    }
    let longest = code.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest.max(2) + 1);
    Some(format!("{fence}text\n{code}\n{fence}"))
}

/// A table of facts, which is one with a heading cell and no table inside it.
fn table(element: ElementRef<'_>, depth: usize) -> Option<String> {
    let inner: Vec<ElementRef<'_>> = element
        .descendants()
        .skip(1)
        .filter_map(ElementRef::wrap)
        .collect();
    let named = |name: &str| inner.iter().any(|cell| cell.value().name() == name);
    if !named("th") || named("table") {
        return None;
    }
    let rows: Vec<Vec<String>> = inner
        .iter()
        .filter(|row| row.value().name() == "tr")
        .map(|row| {
            row.children()
                .filter_map(ElementRef::wrap)
                .filter(|cell| matches!(cell.value().name(), "td" | "th"))
                .map(|cell| one_line(cell, depth))
                .collect()
        })
        .filter(|cells: &Vec<String>| !cells.is_empty())
        .collect();
    let columns = rows.iter().map(Vec::len).max()?;
    let mut lines = Vec::with_capacity(rows.len() + 1);
    for (at, mut cells) in rows.into_iter().enumerate() {
        cells.resize(columns, String::new());
        lines.push(format!("| {} |", cells.join(" | ")));
        if at == 0 {
            lines.push(format!("|{}", " --- |".repeat(columns)));
        }
    }
    Some(lines.join("\n"))
}

fn web_address(href: &str) -> Option<String> {
    let url = url::Url::parse(href.trim()).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| url.into())
}

/// The paragraph being written.
struct Line<'a> {
    pictures: &'a Pictures,
    text: String,
    /// White space seen since the last word.
    space: bool,
    /// Opening marks waiting for the word they go against.
    pending: String,
    /// The lengths of the marks that are open.
    marks: Vec<usize>,
}

impl<'a> Line<'a> {
    fn new(pictures: &'a Pictures) -> Self {
        Self {
            pictures,
            text: String::new(),
            space: false,
            pending: String::new(),
            marks: Vec::new(),
        }
    }

    /// Where the library keeps the picture `element` shows.
    fn kept(&self, element: ElementRef<'_>) -> Option<String> {
        let source = element.value().attr("src")?;
        self.pictures.get(&web_address(source)?).cloned()
    }

    fn words(&mut self, raw: &str) {
        if raw.starts_with(char::is_whitespace) {
            self.space = true;
        }
        for (at, word) in raw.split_whitespace().enumerate() {
            if at > 0 {
                self.space = true;
            }
            self.before_word();
            self.escape(word);
        }
        if raw.ends_with(char::is_whitespace) {
            self.space = true;
        }
    }

    fn before_word(&mut self) {
        if self.space && !self.text.is_empty() && !self.text.ends_with('\n') {
            self.text.push(' ');
        }
        self.space = false;
        self.text.push_str(&std::mem::take(&mut self.pending));
    }

    fn open(&mut self, mark: &str) {
        self.pending.push_str(mark);
    }

    /// Writes `word` so that none of it is read as Markdown.
    fn escape(&mut self, word: &str) {
        let at_start = self.text.is_empty() || self.text.ends_with('\n');
        // A number and a full stop at the start of a line would begin a list.
        let digits = word.len() - word.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let numbered = at_start && digits > 0 && matches!(&word[digits..], "." | ")");
        for (at, c) in word.char_indices() {
            if matches!(
                c,
                '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '#' | '~' | '|' | '&' | '!'
            ) || (at == 0 && at_start && matches!(c, '-' | '+' | '='))
                || (numbered && at == digits)
            {
                self.text.push('\\');
            }
            self.text.push(c);
        }
    }

    fn code(&mut self, code: &str) {
        let code = code.split_whitespace().collect::<Vec<_>>().join(" ");
        if code.is_empty() {
            return;
        }
        self.before_word();
        let longest = code.split(|c| c != '`').map(str::len).max().unwrap_or(0);
        let ticks = "`".repeat(longest + 1);
        let pad = if longest > 0 { " " } else { "" };
        for part in [&ticks, pad, &code, pad, &ticks] {
            self.text.push_str(part);
        }
    }

    /// Writes finished Markdown that stands for `element`, keeping the spaces around it.
    fn markup(&mut self, markdown: &str, element: ElementRef<'_>) {
        let words: String = element.text().collect();
        if words.starts_with(char::is_whitespace) {
            self.space = true;
        }
        self.before_word();
        self.text.push_str(markdown);
        self.space = words.ends_with(char::is_whitespace);
    }

    fn hard_break(&mut self) {
        if !self.text.is_empty() && !self.text.ends_with('\n') && self.marks.is_empty() {
            self.text.push_str("\\\n");
        } else {
            self.space = true;
        }
    }

    fn end(&mut self, out: &mut Vec<String>) {
        if !self.marks.is_empty() {
            self.space = true;
            return;
        }
        let text = std::mem::take(&mut self.text);
        let text = text.trim_end_matches("\\\n").trim();
        if !text.is_empty() {
            out.push(text.to_owned());
        }
        self.space = false;
        self.pending.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn markdown(html: &str) -> String {
        let body: String = Html::parse_fragment(html).root_element().text().collect();
        formatted_article(html, &body, &Pictures::new()).expect("markdown")
    }

    #[test]
    fn keeps_the_shape_of_a_page() {
        let html = r#"
            <article>
              <h2>Reading the tide</h2>
              <p>Springs run <strong>higher </strong>than <em>neaps</em>,
                 see <a href="https://example.org/tables">the tables</a>.</p>
              <ul><li>Weir</li><li>Lock<ol><li>gate</li></ol></li></ul>
              <blockquote><p>Herons wait.</p><p>So do we.</p></blockquote>
              <pre>let low = 0.4;
let high = 3.1;</pre>
              <table><tr><th>Day</th><th>Height</th></tr><tr><td>Mon</td><td>3.1</td></tr></table>
              <hr>
              <div>One<br>Two <code>a_b</code></div>
            </article>"#;
        assert_eq!(
            markdown(html),
            [
                "## Reading the tide",
                "Springs run **higher** than *neaps*, see [the tables](<https://example.org/tables>).",
                "- Weir\n- Lock\n  \n  1. gate",
                "> Herons wait.\n> \n> So do we.",
                "```text\nlet low = 0.4;\nlet high = 3.1;\n```",
                "| Day | Height |\n| --- | --- |\n| Mon | 3.1 |",
                "---",
                "One\\\nTwo `a_b`",
            ]
            .join("\n\n")
        );
    }

    #[test]
    fn shows_a_pages_words_as_written() {
        assert_eq!(
            markdown(
                "<p>1. not a list, *not emphasis* &lt;b&gt; [x](y)</p><p>- nor this # one</p>"
            ),
            "1\\. not a list, \\*not emphasis\\* \\<b\\> \\[x\\](y)\n\n\\- nor this \\# one"
        );
        // Marks that Markdown would not read are left out.
        assert_eq!(
            markdown("<p>a<b>\u{2019}s</b> and <b>(one)</b>two</p>"),
            "a\u{2019}s and (one)two"
        );
    }

    #[test]
    fn a_link_that_is_not_to_the_web_is_only_its_words() {
        assert_eq!(
            markdown(r#"<p><a href="javascript:x()">Run</a> <a href="/here">here</a></p>"#),
            "Run here"
        );
    }

    #[test]
    fn words_that_were_rewritten_are_not_replaced() {
        let none = Pictures::new();
        assert_eq!(
            formatted_article("<p>Old words</p>", "New words", &none),
            None
        );
        assert!(formatted_article("<p>Old</p><p>words</p>", "Old words", &none).is_some());
        assert_eq!(formatted_article("", "", &none), None);
    }

    #[test]
    fn shows_the_pictures_the_library_keeps_where_the_page_has_them() {
        let html = r#"<p>Weir</p>
            <a href="https://example.org/full"><img src="https://example.org/a.jpg" alt="A [heron]"></a>
            <ul><li><img src="https://example.org/b.png"></li></ul>
            <p>Lock <img src="https://example.org/gone.jpg" alt="gone"> gate</p>"#;
        assert_eq!(
            article_image_urls(html),
            [
                "https://example.org/a.jpg",
                "https://example.org/b.png",
                "https://example.org/gone.jpg",
            ]
        );
        let kept = Pictures::from([
            ("https://example.org/a.jpg".to_owned(), "a.jpg".to_owned()),
            ("https://EXAMPLE.org/b.png".to_owned(), "b.png".to_owned()),
        ]);
        let body: String = Html::parse_fragment(html).root_element().text().collect();
        assert_eq!(
            formatted_article(html, &body, &kept).as_deref(),
            Some("Weir\n\n![A \\[heron\\]](<a.jpg>)\n\n- ![](<b.png>)\n\nLock gate")
        );
    }

    #[test]
    fn numbers_footnotes_and_drops_the_way_back() {
        let html = concat!(
            r##"<p>Weir<sup><a href="https://example.org/a#fn:1">1</a></sup> and"##,
            r##" lock<a href="https://example.org/a#cite_note-12"><sup>[12]</sup></a>.</p>"##,
            r##"<ol><li>Kew. <a href="https://example.org/a#fnref:1">↩︎</a></li>"##,
            r##"<li><b><a href="https://example.org/a#cite_ref-12">^</a></b> Tables.</li></ol>"##,
        );
        assert_eq!(
            markdown(html),
            "Weir\u{b9} and lock\u{b9}\u{b2}.\n\n1. Kew.\n2. Tables."
        );
        // A raised number that leads somewhere else stays a link.
        assert_eq!(
            markdown(r#"<p>Area<sup><a href="https://example.org/sizes">2</a></sup></p>"#),
            "Area[2](<https://example.org/sizes>)"
        );
    }

    #[test]
    fn links_to_an_embedded_video() {
        let html = concat!(
            "<p>Weir</p>",
            r#"<iframe src="https://www.youtube-nocookie.com/embed/abc?start=4" title="At [dawn]"></iframe>"#,
            r#"<iframe src="https://player.vimeo.com/video/76979871"></iframe>"#,
            r#"<iframe src="https://evil.example/embed/abc"></iframe>"#,
        );
        assert_eq!(
            markdown(html),
            [
                "Weir",
                "[Watch on YouTube: At \\[dawn\\]](<https://www.youtube.com/watch?v=abc>)",
                "[Watch on Vimeo](<https://vimeo.com/76979871>)",
            ]
            .join("\n\n")
        );
    }

    #[test]
    fn markup_nested_without_end_is_read_as_words() {
        let html = format!("{}deep{}", "<div>".repeat(5000), "</div>".repeat(5000));
        assert!(markdown(&html).contains("deep"));
    }
}
