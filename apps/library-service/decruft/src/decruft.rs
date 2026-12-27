use ego_tree::NodeId;
use scraper::Html;

use crate::callouts;
use crate::cleanup;
use crate::content;
use crate::dom;
use crate::extractors;
use crate::footnotes;
use crate::math;
use crate::metadata;
use crate::noscript;
use crate::page::{self, Page};
use crate::patterns;
use crate::schema_org;
use crate::standardize;
use crate::streaming_ssr;
use crate::tidy;
use crate::types::{DebugInfo, DecruftOptions, DecruftResult, Metadata, Removal};

/// What one attempt at reading a page takes out, and where it looks.
#[derive(Clone, Copy)]
#[expect(clippy::struct_excessive_bools)]
struct Attempt {
    /// The element that holds the content, when it is known.
    main: Option<NodeId>,
    named_as_clutter: bool,
    hidden: bool,
    low_scoring: bool,
    by_pattern: bool,
}

struct Read {
    content: String,
    word_count: usize,
    image: Option<String>,
    main: String,
    removals: Vec<Removal>,
}

/// Parse HTML and extract clean, readable content.
///
/// Reads what the page says about itself, tries the extractors for known
/// sites, and otherwise finds the element with the content and takes the
/// clutter out of it. A page that then has next to no text is read again with
/// less taken out.
///
/// # Examples
///
/// ```
/// use decruft::{parse, DecruftOptions};
///
/// let html = "<html><body><article><p>Hello world</p></article></body></html>";
/// let result = parse(html, &DecruftOptions::default());
/// assert!(result.content.contains("Hello world"));
/// ```
#[must_use]
pub fn parse(html_str: &str, options: &DecruftOptions) -> DecruftResult {
    let sanitized = sanitize_html_comments(html_str);
    let mut html = Html::parse_document(&repair_surrogate_pairs(&sanitized));
    let schema_data = schema_org::extract_schema_org(&html);
    let meta = metadata::extract_metadata(&html, options.url.as_deref(), schema_data.as_ref());

    if let Some(result) = try_extractors(&html, options, &meta) {
        return result;
    }

    noscript::resolve_noscript_images(&mut html);
    streaming_ssr::resolve_streaming_ssr(&mut html);
    standardize::strip_unsafe_elements(&mut html);
    let schema_text = schema_data.as_ref().and_then(schema_org::get_text);
    let reader = Reader {
        html,
        schema_text,
        meta: &meta,
        options,
    };
    let read = reader.read();
    DecruftResult {
        content: read.content,
        title: meta.title,
        description: meta.description,
        image: read.image.or(meta.image),
        published: meta.published,
        author: meta.author,
        word_count: read.word_count,
        extractor_type: None,
        debug: options.debug.then_some(DebugInfo {
            content_selector: read.main,
            removals: read.removals,
        }),
    }
}

struct Reader<'a> {
    html: Html,
    schema_text: Option<String>,
    meta: &'a Metadata,
    options: &'a DecruftOptions,
}

impl Reader<'_> {
    fn read(&self) -> Read {
        let full = Attempt {
            main: None,
            named_as_clutter: true,
            hidden: true,
            low_scoring: true,
            by_pattern: true,
        };
        let mut best = self.attempt(full);
        // Little more text means that the names were right about a short
        // article. Much more means that they were not.
        if best.word_count < 200 {
            let read = self.attempt(Attempt {
                named_as_clutter: false,
                ..full
            });
            if read.word_count > best.word_count * 2 {
                best = read;
            }
        }
        // Some pages wait for a script to show their content.
        if best.word_count < 50 {
            let read = self.attempt(Attempt {
                hidden: false,
                ..full
            });
            if read.word_count > best.word_count * 2 {
                best = read;
            }
            if let Some(main) = cleanup::largest_hidden(&self.html) {
                let read = self.attempt(Attempt {
                    main: Some(main),
                    hidden: false,
                    named_as_clutter: false,
                    ..full
                });
                let least = (best.word_count * 7 / 10).max(20);
                let is_focused = read.word_count > least && read.content.len() < best.content.len();
                if read.word_count > best.word_count || is_focused {
                    best = read;
                }
            }
        }
        // The cards of a list of articles are clutter on any other page.
        if best.word_count < 50 {
            let read = self.attempt(Attempt {
                named_as_clutter: false,
                low_scoring: false,
                by_pattern: false,
                ..full
            });
            if read.word_count > best.word_count {
                best = read;
            }
        }
        self.schema_read(full, &best).unwrap_or(best)
    }

    /// The article as the page's schema.org data has it, when that is much
    /// longer than what was read.
    fn schema_read(&self, full: Attempt, best: &Read) -> Option<Read> {
        let text = self.schema_text.as_ref()?;
        let word_count = dom::count_words_html(text);
        if word_count * 2 <= best.word_count * 3 {
            return None;
        }
        if let Some(main) = self.element_with(text) {
            let read = self.attempt(Attempt {
                main: Some(main),
                ..full
            });
            return Some(read).filter(|read| read.word_count > best.word_count);
        }
        Some(Read {
            content: standardize::sanitize_html_string(text),
            word_count,
            image: None,
            main: "schema.org".to_string(),
            removals: Vec::new(),
        })
    }

    /// The smallest element that starts with a text and holds most of it.
    fn element_with(&self, text: &str) -> Option<NodeId> {
        let plain = dom::strip_html_tags(text);
        let start = plain.trim().split("\n\n").next()?;
        let start: String = start.chars().take(100).collect();
        let start = start.trim();
        if start.is_empty() {
            return None;
        }
        let words = dom::count_words(&plain);
        let all = self.html.select(page::css("body *"));
        let holding = all.filter_map(|element| {
            let own = page::raw_text(element);
            let count = own.contains(start).then(|| dom::count_words(&own))?;
            (count * 5 >= words * 4).then_some((count, element.id()))
        });
        let smallest = holding.min_by_key(|(count, _)| *count);
        smallest.map(|(_, element)| element)
    }

    fn attempt(&self, attempt: Attempt) -> Read {
        let mut html = self.html.clone();
        let main = attempt.main.unwrap_or_else(|| {
            let main = content::find_main_content(&html);
            let text = self.schema_text.as_ref();
            let text = text.filter(|_| dom::is_tag(&html, main, "body"));
            text.and_then(|text| self.element_with(text))
                .unwrap_or(main)
        });
        let path = if self.options.debug {
            dom::selector_path(&html, main)
        } else {
            String::new()
        };

        // Formulas go first, before their class names read as clutter.
        math::standardize_math(&mut html, main);
        let mut page = Page {
            html: &mut html,
            main,
            removals: self.options.debug.then(Vec::new),
        };
        if self.meta.published.is_some() || self.meta.author.is_some() {
            patterns::remove_details_beside_title(&mut page);
        }
        cleanup::adopt_footnotes(&mut page);
        footnotes::standardize_footnotes(page.html, main);
        callouts::standardize_callouts(page.html, main);
        cleanup::remove_small_images(&mut page);
        if attempt.hidden {
            cleanup::remove_hidden(&mut page);
        }
        if attempt.by_pattern {
            patterns::remove_eyebrow(&mut page);
        }
        cleanup::remove_clutter(&mut page, attempt.named_as_clutter, attempt.hidden);
        if attempt.low_scoring {
            cleanup::remove_low_scoring(&mut page);
        }
        let url = self.options.url.as_deref();
        if attempt.by_pattern {
            patterns::remove_by_pattern(&mut page, url, self.meta);
        }
        tidy::tidy(&mut page, self.meta.title.as_deref());
        if let Some(url) = url {
            standardize::resolve_urls(page.html, main, url);
        }
        cleanup::remove_copied_images(&mut page);
        let cover = self.meta.image.as_deref();
        let image = cover.and_then(|cover| cleanup::remove_cover(&mut page, cover));
        let removals = page.removals.unwrap_or_default();

        let content = dom::outer_html(&html, main);
        Read {
            word_count: dom::count_words_html(&content),
            content,
            image,
            main: path,
            removals,
        }
    }
}

/// Repair HTML numeric character references for surrogate pairs.
///
/// Draft.js (used by X/Twitter articles) splits emoji at the JS
/// surrogate boundary, producing high/low surrogate char refs that
/// may be separated by HTML tags: `&#55357;<span>&#56580;`.
/// html5ever replaces lone surrogates with U+FFFD, destroying the
/// emoji.
///
/// This function finds high surrogate char refs followed by a low
/// surrogate char ref (possibly separated by HTML tags) and merges
/// them into the correct Unicode character.
fn repair_surrogate_pairs(html: &str) -> String {
    use regex::Regex;
    use std::sync::LazyLock;

    // Match a high surrogate char ref, optionally followed by HTML
    // tags (no text content between them), then a low surrogate ref.
    // The tags between surrogates are captured as a single group
    // using a greedy match of tag sequences.
    static SURROGATE_PAIR_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)&#(?:x([dD][89aAbB][0-9a-fA-F]{2})|(5[5-6]\d{3}));((?:<[^>]*>)*)&#(?:x([dD][cCdDeEfF][0-9a-fA-F]{2})|(5[6-7]\d{3}));"
        )
        .expect("surrogate pair regex is valid")
    });

    SURROGATE_PAIR_RE
        .replace_all(html, |caps: &regex::Captures| {
            let high = parse_surrogate_cap(caps, 1, 2);
            let low = parse_surrogate_cap(caps, 4, 5);
            match (high, low) {
                (Some(h), Some(l))
                    if (0xD800..=0xDBFF).contains(&h) && (0xDC00..=0xDFFF).contains(&l) =>
                {
                    let code_point = ((h - 0xD800) << 10) + (l - 0xDC00) + 0x10000;
                    let tags = caps.get(3).map_or("", |m| m.as_str());
                    char::from_u32(code_point)
                        .map_or_else(|| caps[0].to_string(), |c| format!("{tags}{c}"))
                }
                _ => caps[0].to_string(),
            }
        })
        .into_owned()
}

/// Parse a surrogate value from a regex capture: group `hex_idx` is
/// the hex digits, group `dec_idx` is the decimal digits.
fn parse_surrogate_cap(caps: &regex::Captures, hex_idx: usize, dec_idx: usize) -> Option<u32> {
    if let Some(hex) = caps.get(hex_idx) {
        u32::from_str_radix(hex.as_str(), 16).ok()
    } else if let Some(dec) = caps.get(dec_idx) {
        dec.as_str().parse::<u32>().ok()
    } else {
        None
    }
}

/// Strip HTML-like tags from inside comments to prevent html5ever
/// from mis-parsing the DOM tree. Comments containing `<p>`, `<br>`,
/// etc. can break sibling element detection.
fn sanitize_html_comments(html: &str) -> String {
    let mut result = String::with_capacity(html.len());
    let mut remaining = html;

    while let Some(start) = remaining.find("<!--") {
        result.push_str(&remaining[..start]);
        let after_open = &remaining[start + 4..];
        if let Some(end) = after_open.find("-->") {
            result.push_str("<!--");
            let comment_body = &after_open[..end];
            // Replace < and > inside the comment with safe chars
            for ch in comment_body.chars() {
                match ch {
                    '<' | '>' => result.push('\u{FFFD}'),
                    _ => result.push(ch),
                }
            }
            result.push_str("-->");
            remaining = &after_open[end + 3..];
        } else {
            // Unclosed comment: push rest as-is
            result.push_str(&remaining[start..]);
            remaining = "";
        }
    }
    result.push_str(remaining);
    result
}

/// Resolve the content root node.
///
/// When `content_selector` is set it is a hard override: the first
/// matching element, or `None` when nothing matches — no fall back to
/// auto-detection (defuddle's "bypassing auto-detection"). When unset,
/// auto-detect the main content.
/// Sanitize extractor-produced HTML through the same pipeline as
/// the general extraction path: strip unsafe elements, resolve
/// relative URLs, and clean non-allowed attributes.
fn sanitize_extractor_content(html_str: &str, url: Option<&str>) -> String {
    let mut html = Html::parse_fragment(html_str);
    standardize::strip_unsafe_elements(&mut html);
    let root = html.tree.root().id();
    if let Some(base) = url {
        standardize::resolve_urls(&mut html, root, base);
    }
    standardize::clean_attributes(&mut html, root, true);
    dom::inner_html(&html, root)
}

/// Try specialized extractors before the general pipeline. Returns `Some` with
/// the result if an extractor matched and found something to read.
fn try_extractors(html: &Html, options: &DecruftOptions, meta: &Metadata) -> Option<DecruftResult> {
    let url = options.url.as_deref();
    let bbcode = || {
        let read = extractors::bbcode::extract_bbcode_content(html)?;
        let about = Metadata {
            title: read.title,
            author: read.author,
            ..Metadata::default()
        };
        Some((read.html, about, "bbcode"))
    };
    let substack = || {
        let read = extractors::substack::extract_substack_content(html, url)?;
        let about = Metadata {
            title: read.title,
            author: read.author,
            image: read.image,
            ..Metadata::default()
        };
        Some((read.html, about, "substack"))
    };
    let site = || {
        let (read, name) = extractors::try_extract(html, url, true)?;
        let about = Metadata {
            title: read.title,
            author: read.author,
            image: read.image,
            published: read.published,
            description: read.description,
        };
        Some((read.content, about, name))
    };
    let (content, about, name) = bbcode().or_else(substack).or_else(site)?;
    let word_count = dom::count_words_html(&content);
    if word_count == 0 {
        return None;
    }
    let or_meta = |own: Option<String>, meta: &Option<String>| {
        let own = own.filter(|own| !own.trim().is_empty());
        own.or_else(|| meta.clone())
    };
    Some(DecruftResult {
        content: sanitize_extractor_content(&content, url),
        title: or_meta(about.title, &meta.title),
        description: or_meta(about.description, &meta.description),
        image: or_meta(meta.image.clone(), &about.image),
        published: or_meta(about.published, &meta.published),
        author: or_meta(about.author, &meta.author),
        word_count,
        extractor_type: Some(name),
        debug: None,
    })
}
