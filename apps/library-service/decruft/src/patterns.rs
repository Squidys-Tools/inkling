//! Takes out clutter that only its words and its place in the text give away:
//! dates and bylines above the text, related articles and sign-ups below it.

use std::sync::LazyLock;

use ego_tree::NodeId;
use regex::Regex;
use scraper::{ElementRef, Html};
use url::Url;

use crate::dom::count_words;
use crate::page::{
    self, Page, css, has, is_any, is_inside, length, link_share, next, parent, previous, raw_text,
    text, words,
};
use crate::selectors::CONTENT;
use crate::types::Metadata;

const HEADINGS: &[&str] = &["h1", "h2", "h3", "h4", "h5", "h6"];
const MONTHS: &str = "(?:Jan(?:uary)?|Feb(?:ruary)?|Mar(?:ch)?|Apr(?:il)?|May|June?|July?|Aug(?:ust)?|Sep(?:t(?:ember)?)?|Oct(?:ober)?|Nov(?:ember)?|Dec(?:ember)?)";

macro_rules! pattern {
    ($name:ident, $pattern:expr) => {
        static $name: LazyLock<Regex> =
            LazyLock::new(|| Regex::new($pattern).expect("a valid pattern"));
    };
}

pattern!(
    DATE,
    r"(?i)(?:(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-z]*\s+\d{1,2}|\d{1,2}(?:st|nd|rd|th)?\s+(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-z]*|\d{4}[-/]\d{1,2}[-/]\d{1,2})"
);
pattern!(
    AGO,
    r"(?i)\b\d+\s+(?:second|minute|hour|day|week|month|year)s?\s+ago\b"
);
pattern!(
    READ_TIME,
    r"(?i)\d+\s*min(?:ute)?s?\s+read\b|(?:read(?:ing)?\s+time)\s*:?\s*\d+\s*min(?:ute)?s?\b"
);
pattern!(BY, r"(?i)^(?:posted\s+)?by\s+\S");
pattern!(
    LABEL,
    r"(?i)^(?:date|published|updated|posted|from|to|subject)\s*:"
);
pattern!(
    BOILERPLATE,
    concat!(
        r"(?i)^This (?:article|story|piece) (?:appeared|was published|originally appeared) in\b",
        r"|^A version of this (?:article|story) (?:appeared|was published) in\b",
        r"|^Originally (?:published|appeared) (?:in|on|at)\b",
        r"|^Any re-?use permitted\b",
        r"|^©\s*(?:Copyright\s+)?\d{4}",
        r"|^Comments$",
        r"|^Leave a (?:comment|reply)$",
        r"|^Loading\.{3}$",
        r"|^Affiliate links\b.*\b(?:earn|commission)",
        r"|\bRead our Comment Policy\b",
        r"|^Thank you for (?:being part of|joining) our community\b",
    )
);
pattern!(
    NEWSLETTER,
    r"(?is)\bsubscribe\b.{0,40}\bnewsletter\b|\bnewsletter\b.{0,40}\bsubscribe\b|\bsign[- ]up\b.{0,80}\b(?:newsletter|email alert)|\b(?:don'?t (?:want to )?miss|never miss)\b.{0,80}\b(?:latest|best|exclusive|reports?|updates?|source)"
);
pattern!(
    COUNTER,
    r"(?i)^\d+\s+(?:Likes?|Comments?|Shares?|Retweets?|Reposts?|Restacks?)$"
);
pattern!(
    CONTACT,
    r"(?i)^(?:written by|(?:author|contact|reporter|correspondent)s?)$"
);
pattern!(SHARE, r"(?i)^(?:share|follow|authors?|written\s+by)$");
pattern!(
    ADDRESS,
    r"[\w.-]+@[\w.-]+\.\w+|\(?\d{3}\)?[\s.‑–-]?\d{3}[\s.‑–-]?\d{4}"
);
pattern!(
    RELATED,
    r"(?i)^(?:related (?:posts?|articles?|content|stories|reads?|reading)|you (?:might|may|could) (?:also )?(?:like|enjoy|be interested in)|read (?:next|more|also)|further reading|see also|more (?:from .*|from|articles?|posts?|like this)|more to (?:read|explore)|explore more|about (?:the )?author|latest (?:news|events?|posts?|articles?|stories)(?:\s*[&+]\s*(?:news|events?|posts?|articles?|stories))?)$"
);
pattern!(
    SIGN_UP,
    r"(?i)^(?:subscribe|sign up|follow us|share this|stay (?:updated|connected)|join (?:us|our)|search (?:the |our )?(?:site|blog|archives?|newsroom|website|catalog|store|shop|database))$"
);
pattern!(
    LISTEN,
    r"(?i)\blisten\s+to\s+(?:this\s+)?(?:article|story|post|episode|podcast)\b"
);
pattern!(
    CONTENTS,
    r"(?i)^(?:table of )?contents$|^on this page$|^in this (?:article|guide|post)$"
);

fn is_heading_or_holds_one(element: ElementRef<'_>) -> bool {
    is_any(element, HEADINGS) || has(element, "h1, h2, h3, h4, h5, h6")
}

fn ends_sentence(text: &str) -> bool {
    text.ends_with(['.', '!', '?'])
}

fn holds_sentence(text: &str) -> bool {
    text.contains(['.', '!', '?'])
}

/// Text to compare titles by, whatever their quotes and dashes.
fn normalized(text: &str) -> String {
    let plain: String = text
        .chars()
        .map(|c| match c {
            '\u{2018}'..='\u{201b}' => '\'',
            '\u{2012}'..='\u{2015}' => '-',
            '\u{201c}'..='\u{201f}' => '"',
            _ => c,
        })
        .collect();
    let plain = plain.replace('\u{2026}', "...").to_lowercase();
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether nothing is left of a text but the words of a date.
fn without_date(text: &str) -> String {
    static WORDS: LazyLock<Regex> = LazyLock::new(|| {
        let days = "(?:Mon(?:day)?|Tue(?:s(?:day)?)?|Wed(?:nesday)?|Thu(?:rs(?:day)?)?|Fri(?:day)?|Sat(?:urday)?|Sun(?:day)?)";
        let words = format!(r"(?i)\b(?:{MONTHS}|{days}|\d+(?:st|nd|rd|th)?)\b");
        Regex::new(&words).expect("a valid pattern")
    });
    WORDS.replace_all(text, "").into_owned()
}

/// A label above the title, such as the section of a newspaper.
pub fn remove_eyebrow(page: &mut Page<'_>) {
    const PLAIN: &str = "img, picture, video, iframe, figure, table, pre, code, time, [datetime], h1, h2, h3, h4, h5, h6, ul, ol, blockquote";
    let heading = page.find("h1").into_iter().next();
    let heading = heading.or_else(|| page.find("h2").into_iter().next());
    let Some(mut around) = heading.and_then(|heading| page.get(heading)) else {
        return;
    };
    while previous(around).is_none() {
        match parent(around).filter(|above| above.id() != page.main) {
            Some(above) => around = above,
            None => break,
        }
    }
    let Some(label) = previous(around) else {
        return;
    };
    let text = text(label);
    let is_label = (1..=6).contains(&count_words(&text))
        && length(&text) <= 40
        && !holds_sentence(&text)
        && !DATE.is_match(&text)
        && !has(label, PLAIN);
    if is_label {
        page.remove(label.id(), "label above the title");
    }
}

/// The date and the writer beside the title, which the page's details hold.
pub fn remove_details_beside_title(page: &mut Page<'_>) {
    static FULL_DATE: LazyLock<Regex> = LazyLock::new(|| {
        let date = format!(
            r"(?i)\b(?:{MONTHS}\s+\d{{1,2}}[\s,]+\d{{4}}|\d{{1,2}}(?:st|nd|rd|th)?\s+{MONTHS}\s+\d{{4}}|\d{{4}}[-/]\d{{1,2}}[-/]\d{{1,2}})\b"
        );
        Regex::new(&date).expect("a valid pattern")
    });
    let Some(title) = page.find("h1").into_iter().next() else {
        return;
    };
    let siblings = std::iter::successors(page.get(title).and_then(next), |node| next(*node));
    let details = siblings.take(3).find(|node| {
        let text = text(*node);
        let mut parts = node.select(css("p, time")).map(page::text);
        (1..300).contains(&length(&text))
            && (FULL_DATE.is_match(&text) || parts.any(|part| FULL_DATE.is_match(&part)))
    });
    if let Some(details) = details.map(|details| details.id()) {
        page.remove(details, "details beside the title");
    }
}

/// The first block of prose after the title, or on the whole page. What goes
/// by its place above the text goes by this.
fn content_start(page: &Page<'_>, title: &str) -> Option<NodeId> {
    let main = page.main()?;
    let title = normalized(title);
    let mut headings = main.select(css("h1, h2"));
    let heading =
        headings.find(|heading| !title.is_empty() && normalized(&raw_text(*heading)) == title);
    let first = |blocks: &mut dyn Iterator<Item = ElementRef<'_>>| {
        let mut container = None;
        for block in blocks.filter(|block| is_prose(*block)) {
            // A wrapper reads as prose when a paragraph inside of it does.
            if is_any(block, &["p", "blockquote", "font"]) {
                return Some(block.id());
            }
            container = container.or(Some(block.id()));
        }
        let mut best = page.get(container?)?;
        loop {
            let mut inner = best.child_elements().filter(|child| is_prose(*child));
            match (inner.next(), inner.next()) {
                (Some(only), None) => best = only,
                _ => return Some(best.id()),
            }
        }
    };
    let all = || main.descendent_elements().skip(1);
    if let Some(heading) = heading {
        let mut after = all().skip_while(|block| block.id() != heading.id()).skip(1);
        if let Some(found) = first(&mut after) {
            return Some(found);
        }
    }
    first(&mut all())
}

fn is_prose(block: ElementRef<'_>) -> bool {
    const DIALOG: &str = r#"[role="dialog"], [role="alertdialog"]"#;
    const BLOCKS: &[&str] = &["p", "div", "section", "article", "blockquote", "font"];
    pattern!(HIDDEN, r"\b(?:isHidden(?:-[A-Za-z0-9_]+)?|is-hidden)\b");
    pattern!(BYLINE, r"(?i)^by\s+\S");
    if !is_any(block, BLOCKS)
        || is_inside(block, &["aside", "nav", "header", "footer", "form"])
        || HIDDEN.is_match(block.attr("class").unwrap_or_default())
    {
        return false;
    }
    let text = text(block);
    let words = count_words(&text);
    if words < 7
        || !holds_sentence(&text)
        || (words < 15 && BYLINE.is_match(&text))
        || (words < 20 && DATE.is_match(&text))
        || (is_any(block, &["div"]) && !has(block, "p"))
        || has(block, DIALOG)
        || has(block, "script, style")
    {
        return false;
    }
    let dialog = css(DIALOG);
    let links = block.select(css("a")).map(|link| length(&raw_text(link)));
    links.sum::<usize>() * 10 <= length(&text) * 7
        && !page::with_ancestors(block).any(|above| dialog.matches(&above))
}

pub fn remove_by_pattern(page: &mut Page<'_>, url: Option<&str>, about: &Metadata) {
    let start = content_start(page, about.title.as_deref().unwrap_or_default());
    let mut cleaner = Cleaner {
        start,
        url: url.and_then(|url| Url::parse(url).ok()),
        content: String::new(),
        page,
    };
    cleaner.breadcrumb_list();
    cleaner.banners_above_title();
    cleaner.hero();
    cleaner.players();
    cleaner.content = cleaner.page.main().map(raw_text).unwrap_or_default();
    cleaner.table_of_contents();
    cleaner.details(about);
    cleaner.dates_at_ends();
    cleaner.lists_of_details();
    cleaner.links_to_section();
    cleaner.list_of_other_sites();
    cleaner.related_paragraphs();
    cleaner.thin_ending();
    cleaner.boilerplate();
    cleaner.related_sections();
    cleaner.related_introductions();
    cleaner.related_cards();
    cleaner.newsletters();
    cleaner.contacts();
    cleaner.share_labels();
    cleaner.counters();
    cleaner.tags_below();
}

struct Cleaner<'a, 'b> {
    page: &'a mut Page<'b>,
    /// Where the text of the article starts, when that is known.
    start: Option<NodeId>,
    url: Option<Url>,
    /// The text as it was before its details went.
    content: String,
}

fn host(url: &Url) -> &str {
    let host = url.host_str().unwrap_or_default();
    host.strip_prefix("www.").unwrap_or(host)
}

fn has_prose_after(element: ElementRef<'_>) -> bool {
    let is_prose = |paragraph: ElementRef<'_>| words(paragraph) >= 25;
    let mut after = std::iter::successors(next(element), |node| next(*node));
    after
        .any(|node| (is_any(node, &["p"]) && is_prose(node)) || node.select(css("p")).any(is_prose))
}

impl Cleaner<'_, '_> {
    fn still(&self, node: NodeId) -> Option<ElementRef<'_>> {
        self.page.still(node)
    }

    /// The element's parent, unless that is the content itself.
    fn around<'c>(&self, element: ElementRef<'c>) -> Option<ElementRef<'c>> {
        parent(element).filter(|above| above.id() != self.page.main)
    }

    /// How many characters of the text come before a part of it.
    fn before(&self, part: &str) -> Option<usize> {
        let at = self.content.find(part)?;
        Some(length(&self.content[..at]))
    }

    /// How many characters of the text come after a part of it.
    fn after(&self, part: &str) -> usize {
        let at = self.content.find(part);
        let end = at.map_or(length(part).saturating_sub(1), |at| at + part.len());
        length(self.content.get(end..).unwrap_or_default())
    }

    fn is_above_text(&self, element: ElementRef<'_>) -> bool {
        self.start.is_some_and(|start| {
            self.page.still(start).is_some() && is_before(self.page.html, element.id(), start)
        })
    }

    /// The largest element around this one that holds the same text.
    fn wrapper(&self, element: ElementRef<'_>) -> NodeId {
        let inner = text(element);
        let mut outer = element;
        while let Some(above) = self.around(outer).filter(|above| text(*above) == inner) {
            outer = above;
        }
        outer.id()
    }

    /// The largest element around this one with nothing much above it inside.
    fn section(&self, element: ElementRef<'_>) -> NodeId {
        let mut outer = element;
        while let Some(above) = self.around(outer) {
            let siblings = std::iter::successors(previous(outer), |node| previous(*node));
            if siblings.map(words).sum::<usize>() > 10 {
                break;
            }
            outer = above;
        }
        outer.id()
    }

    /// The largest element around this one that holds only it.
    fn only_child(&self, element: ElementRef<'_>) -> NodeId {
        let mut outer = element;
        while let Some(above) = self
            .around(outer)
            .filter(|above| above.child_elements().count() == 1)
        {
            outer = above;
        }
        outer.id()
    }

    fn remove(&mut self, node: NodeId, reason: &str) {
        self.page.remove(node, reason);
    }

    fn remove_after(&mut self, node: NodeId) {
        let after = std::iter::successors(self.page.get(node).and_then(next), |node| next(*node));
        let after = after.filter(|element| element.attr("id") != Some("footnotes"));
        for node in after.map(|element| element.id()).collect::<Vec<_>>() {
            self.remove(node, "after the end of the text");
        }
    }

    /// Takes out an element and all that comes after it.
    fn remove_from(&mut self, node: NodeId, reason: &str) {
        let around = std::iter::successors(self.page.get(node), |inner| self.around(*inner));
        for node in around.map(|element| element.id()).collect::<Vec<_>>() {
            self.remove_after(node);
        }
        self.remove(node, reason);
    }

    /// A call to act that a page puts before its related articles.
    fn remove_thin_section_before(&mut self, node: NodeId) {
        let Some(before) = self.page.get(node).and_then(previous) else {
            return;
        };
        let is_named = previous(before).is_some_and(is_heading_or_holds_one);
        if words(before) < 50 && !has(before, CONTENT) && !is_named {
            let before = before.id();
            self.remove(before, "thin section before related articles");
        }
    }

    fn breadcrumb_list(&mut self) {
        pattern!(SHALLOW, r"^/[a-zA-Z0-9_-]*/?$");
        let first = self.page.find("ul, ol").into_iter().next();
        let Some(list) = first.and_then(|list| self.still(list)) else {
            return;
        };
        let items: Vec<_> = list.select(css("li")).collect();
        let links: Vec<_> = list.select(css("a")).collect();
        let target = |link: &ElementRef<'_>| link.attr("href").unwrap_or_default().to_string();
        let is_breadcrumb = (2..=8).contains(&items.len())
            && (1..items.len()).contains(&links.len())
            && !has(list, "img, p, figure, blockquote")
            && items.iter().all(|item| words(*item) <= 8)
            && links.iter().all(|link| {
                let target = target(link);
                !target.starts_with("http")
                    && !target.starts_with("//")
                    && raw_text(*link).split_whitespace().count() <= 5
            })
            && links.iter().any(|link| SHALLOW.is_match(&target(link)));
        if is_breadcrumb {
            let node = self.only_child(list);
            self.remove(node, "breadcrumbs");
        }
    }

    fn banners_above_title(&mut self) {
        pattern!(SENTENCE, r"[.!?]\s");
        let Some(title) = self.page.find("h1").into_iter().next() else {
            return;
        };
        for node in self.page.find("a[href]") {
            let Some(link) = self.still(node) else {
                continue;
            };
            let text = text(link);
            let is_banner = has(link, "div")
                && !has(link, "img, picture, video")
                && count_words(&text) <= 25
                && !SENTENCE.is_match(&text)
                && is_before(self.page.html, node, title);
            if is_banner {
                self.remove(node, "banner above the title");
            }
        }
    }

    /// A block with the title, the date and a picture, which leaves an empty
    /// shell behind once its details go.
    fn hero(&mut self) {
        for node in self.page.find("time") {
            let Some(time) = self.still(node).filter(|time| self.is_above_text(*time)) else {
                continue;
            };
            let mut best = None;
            let around = std::iter::successors(self.around(time), |inner| self.around(*inner));
            for block in around.filter(|block| has(*block, "h1, h2")) {
                let details = css("h1, h2, h3, time, [aria-label]");
                let outermost = block.select(details).filter(|detail| {
                    let above = page::with_ancestors(*detail).skip(1);
                    let mut above = above.take_while(|above| above.id() != block.id());
                    !above.any(|above| details.matches(&above))
                });
                let in_details: usize = outermost.map(words).sum();
                if words(block).saturating_sub(in_details) >= 30 {
                    break;
                }
                best = Some(block.id());
            }
            if let Some(best) = best {
                self.remove(best, "title block");
                return;
            }
        }
    }

    /// Players that read the article out.
    fn players(&mut self) {
        for node in self.page.find("audio, video") {
            let Some(media) = self.still(node) else {
                continue;
            };
            if media.attr("src").is_none_or(str::is_empty) && !has(media, "source") {
                continue;
            }
            let mut outer = media;
            while let Some(above) = self.around(outer).filter(|above| words(*above) <= 25) {
                outer = above;
            }
            let text = text(outer);
            let is_player =
                LISTEN.is_match(&text) || (count_words(&text) <= 25 && self.is_above_text(outer));
            if is_player {
                let outer = outer.id();
                self.remove(outer, "player that reads the page");
            }
        }
    }

    fn table_of_contents(&mut self) {
        for node in self.page.find("ul, ol") {
            let Some(list) = self.still(node) else {
                continue;
            };
            let start: String = text(list).chars().take(60).collect();
            let is_near_top = self
                .before(&start)
                .is_some_and(|before| before * 10 <= length(&self.content) * 3);
            let links: Vec<_> = list
                .select(css("a[href]"))
                .filter_map(|link| link.attr("href"))
                .collect();
            let is_here = |link: &&&str| {
                let resolved = self.url.as_ref().and_then(|url| {
                    let link = url.join(link).ok()?;
                    Some(link.path() == url.path() && link.host() == url.host())
                });
                link.starts_with('#') || (link.contains('#') && resolved == Some(true))
            };
            let here = links.iter().filter(is_here).count();
            if !is_near_top
                || here < 3
                || here * 5 < links.len() * 4
                || has(list, CONTENT)
                || css("#footnotes *").matches(&list)
            {
                continue;
            }
            let outer = self.only_child(list);
            let title = self.page.get(outer).and_then(previous);
            let title =
                title.filter(|title| is_any(*title, HEADINGS) && CONTENTS.is_match(&text(*title)));
            if let Some(title) = title.map(|title| title.id()) {
                self.remove(title, "table of contents");
            }
            let around = self.page.get(outer);
            let around = [around.and_then(previous), around.and_then(next)];
            let rules = around.into_iter().flatten();
            let rules = rules.filter(|rule| is_any(*rule, &["hr"]));
            let rules: Vec<_> = rules.map(|rule| rule.id()).collect();
            self.remove(outer, "table of contents");
            for rule in rules {
                self.remove(rule, "rule around the table of contents");
            }
            return;
        }
    }

    /// Dates, bylines and the like, which a page puts in elements of their own.
    fn details(&mut self, about: &Metadata) {
        let known = [&about.title, &about.description];
        let known = known.map(|known| normalized(known.as_deref().unwrap_or_default()));
        let (mut has_byline, mut has_dated_byline) = (false, false);
        for node in self.page.find("p, span, div, time") {
            let Some(element) = self.still(node) else {
                continue;
            };
            let text = text(element);
            let words = count_words(&text);
            if !(1..=15).contains(&words) || is_inside(element, &["pre", "code"]) {
                continue;
            }
            let has_date = DATE.is_match(&text);
            if has_date && self.is_labeled(element) {
                continue;
            }
            let found = if text.eq_ignore_ascii_case("current time in")
                && self.before(&text).is_none_or(|before| before <= 300)
            {
                let outer = self.around(element).unwrap_or(element).id();
                Some((outer, "clock"))
            } else if text.eq_ignore_ascii_case("pinned") {
                Some((node, "label of a pinned post"))
            } else if !self.is_above_text(element) {
                let is_read_time = has_date && is_only_read_time(element, &text);
                is_read_time.then_some((node, "time to read"))
            } else if words >= 3 && known.contains(&normalized(&text)) {
                Some((node, "title or description again"))
            } else if is_details(element, &text, words, has_date) {
                Some((node, "details above the text"))
            } else if is_badge(element, &text, words) {
                Some((node, "category"))
            } else if !has_byline && words >= 2 && BY.is_match(&text) && !ends_sentence(&text) {
                has_byline = true;
                Some((self.wrapper(element), "byline"))
            } else if (has_date || words <= 5) && is_only_read_time(element, &text) {
                let outer = if has_date {
                    node
                } else {
                    self.wrapper(element)
                };
                Some((outer, "time to read"))
            } else if !has_dated_byline && has_date && is_dated_byline(&text, words) {
                has_dated_byline = true;
                Some((self.wrapper(element), "byline with a date"))
            } else {
                let rest = without_date(&text);
                let is_date = has_date
                    && words <= 5
                    && rest.chars().all(|c| c.is_whitespace() || ",/-".contains(c));
                is_date.then(|| (self.wrapper(element), "date"))
            };
            if let Some((node, reason)) = found {
                self.remove(node, reason);
            }
        }
    }

    /// Whether a date belongs to a row with a label, which stays whole.
    fn is_labeled(&self, element: ElementRef<'_>) -> bool {
        let around = std::iter::successors(Some(element), |inner| self.around(*inner));
        let mut short = around.map(text).take_while(|text| count_words(text) <= 15);
        short.any(|text| LABEL.is_match(&text))
    }

    /// Dates on their own right at the start or the end of the text.
    fn dates_at_ends(&mut self) {
        const INLINE: &[&str] = &["i", "em", "span", "b", "strong", "small"];
        for node in self.page.find("time") {
            let Some(time) = self.still(node) else {
                continue;
            };
            let date = text(time);
            let mut outer = time;
            while let Some(above) = self.around(outer).filter(|above| text(*above) == date) {
                if is_any(above, INLINE) {
                    outer = above;
                    continue;
                }
                if is_any(above, &["p"]) {
                    outer = above;
                }
                break;
            }
            let is_at_end =
                self.before(&date).is_none_or(|before| before <= 200) || self.after(&date) <= 200;
            let is_text = |node: ego_tree::NodeRef<'_, scraper::Node>| {
                let text = node.value().as_text();
                text.is_some_and(|text| text.contains(char::is_alphanumeric))
            };
            let is_in_sentence =
                outer.prev_siblings().any(is_text) && outer.next_siblings().any(is_text);
            if count_words(&date) <= 10 && is_at_end && !is_in_sentence {
                let outer = outer.id();
                self.remove(outer, "date at the start or end");
            }
        }
    }

    /// Short lists of labels and values at the start or the end of the text.
    fn lists_of_details(&mut self) {
        for node in self.page.find("ul, ol, dl") {
            let Some(list) = self.still(node) else {
                continue;
            };
            // A list in an item or a cell belongs to that.
            if parent(list).is_some_and(|above| is_inside(above, &["li", "td", "th"]))
                || css("#footnotes *").matches(&list)
            {
                continue;
            }
            let (item, least) = if is_any(list, &["dl"]) {
                ("dd", 1)
            } else {
                ("li", 2)
            };
            let items = list.child_elements();
            let items: Vec<_> = items.filter(|one| is_any(*one, &[item])).collect();
            let all = text(list);
            let is_introduced = previous(list)
                .is_some_and(|above| is_heading_or_holds_one(above) || text(above).ends_with(':'));
            let is_short = |item: &ElementRef<'_>| {
                let text = text(*item);
                count_words(&text) <= 8 && !ends_sentence(&text)
            };
            let is_details = (least..=8).contains(&items.len())
                && (self.before(&all).is_none_or(|before| before <= 500)
                    || self.after(&all) <= 500)
                && !is_introduced
                && items.iter().all(is_short)
                && count_words(&all) <= 30;
            if is_details {
                let outer = self.wrapper(list);
                self.remove(outer, "list of details");
            }
        }
    }

    /// Links back to the section of the site that the page is in.
    fn links_to_section(&mut self) {
        pattern!(INDEX, r"(?i)^index\.(?:html?|php)$");
        let Some(url) = self.url.clone() else {
            return;
        };
        let heading = self.page.find("h1, h2, h3").into_iter().next();
        for node in self.page.find("div, span, p, a[href]") {
            let Some(element) = self.still(node) else {
                continue;
            };
            let own = text(element);
            if count_words(&own) > 10 || has(element, "p, div, section, article") {
                continue;
            }
            let is_link = is_any(element, &["a"]);
            let is_in_prose = is_link
                && self.around(element).is_some_and(|above| text(above) != own)
                && (is_inside(element, &["p"])
                    || !heading.is_some_and(|heading| is_before(self.page.html, node, heading)));
            if is_in_prose {
                continue;
            }
            let link = if is_link {
                Some(element)
            } else {
                element.select(css("a[href]")).next()
            };
            let target = link.and_then(|link| url.join(link.attr("href")?).ok());
            let Some(target) = target.filter(|target| host(target) == host(&url)) else {
                continue;
            };
            let path = target.path();
            let (folder, file) = path.rsplit_once('/').unwrap_or_default();
            let is_index = INDEX.is_match(file) && url.path().starts_with(&format!("{folder}/"));
            let section = format!("{}/", path.strip_suffix('/').unwrap_or(path));
            let is_above = is_index || url.path().starts_with(&section);
            if path != "/" && path != url.path() && is_above {
                self.remove(node, "link to the section");
            }
        }
    }

    /// A list of links to other sites that ends the text, such as things to
    /// buy.
    fn list_of_other_sites(&mut self) {
        let Some(url) = self.url.clone() else {
            return;
        };
        for node in self.page.find("h2, h3, h4, h5, h6") {
            let heading = self.still(node);
            let Some(list) = heading
                .and_then(next)
                .filter(|it| is_any(*it, &["ul", "ol"]))
            else {
                continue;
            };
            let items = list.child_elements().filter(|item| is_any(*item, &["li"]));
            let items: Vec<_> = items.collect();
            let mut around = std::iter::successors(Some(list), |inner| self.around(*inner));
            let is_last = around.all(|element| {
                let mut after = std::iter::successors(next(element), |node| next(*node));
                after.all(|node| text(node).is_empty())
            });
            let leads_away = |item: &ElementRef<'_>| {
                let links: Vec<_> = item.select(css("a[href]")).collect();
                let is_here = |link: &ElementRef<'_>| {
                    let target = url.join(link.attr("href").unwrap_or_default());
                    target.is_ok_and(|target| host(&target) == host(&url))
                };
                !links.is_empty()
                    && !links.iter().any(is_here)
                    && link_share(*item, &text(*item)) >= 0.6
            };
            if items.len() >= 2 && is_last && items.iter().all(leads_away) {
                let list = list.id();
                self.remove(list, "links to other sites");
                self.remove(node, "links to other sites");
            }
        }
    }

    /// Paragraphs that are nothing but links, in a last block of their own.
    fn related_paragraphs(&mut self) {
        let last = self
            .page
            .main()
            .and_then(|main| main.child_elements().last());
        let mut backwards = std::iter::successors(last, |node| previous(*node));
        let last = backwards.find(|node| !is_any(*node, &["hr", "br"]));
        let Some(last) = last.filter(|last| is_any(*last, &["section", "div", "aside"])) else {
            return;
        };
        let full: Vec<_> = last
            .child_elements()
            .filter(|child| !text(*child).is_empty())
            .collect();
        let is_links = |paragraph: &ElementRef<'_>| {
            let text = text(*paragraph);
            let mut rest = text.clone();
            for link in paragraph.select(css("a[href]")) {
                rest = rest.replace(raw_text(link).trim(), "");
            }
            is_any(*paragraph, &["p"])
                && link_share(*paragraph, &text) > 0.6
                && !holds_sentence(&rest)
        };
        if full.len() >= 2 && full.iter().all(is_links) {
            let last = last.id();
            self.remove(last, "links to related articles");
        }
    }

    /// The last few blocks when they hold a heading and hardly any text.
    fn thin_ending(&mut self) {
        let Some(main) = self.page.main() else {
            return;
        };
        let total = words(main);
        if total <= 300 {
            return;
        }
        let mut ending = Vec::new();
        let mut in_ending = 0;
        let last = main.child_elements().last();
        for element in std::iter::successors(last, |node| previous(*node)) {
            if element.attr("id") == Some("footnotes") {
                continue;
            }
            if is_any(element, &["hr"]) {
                ending.push(element);
                break;
            }
            let in_drawings: usize = element.select(css("svg")).map(words).sum();
            let words = words(element).saturating_sub(in_drawings);
            if words > 25 {
                break;
            }
            in_ending += words;
            ending.push(element);
        }
        let paragraphs = ending
            .iter()
            .filter(|element| is_any(**element, &["p"]) && words(**element) > 5);
        let is_thin = in_ending * 100 < total * 15
            && paragraphs.count() < 2
            && ending
                .iter()
                .any(|element| is_heading_or_holds_one(*element))
            && !ending.iter().any(|element| has(*element, CONTENT));
        if is_thin {
            for node in ending
                .iter()
                .map(|element| element.id())
                .collect::<Vec<_>>()
            {
                self.remove(node, "thin ending");
            }
        }
    }

    /// Sentences that end an article, and all that follows them.
    fn boilerplate(&mut self) {
        let full = self.page.main().map(raw_text).unwrap_or_default();
        for node in self.page.find("p, div, span, section") {
            let Some(element) = self.still(node) else {
                continue;
            };
            let text = text(element);
            if !(1..=50).contains(&count_words(&text))
                || is_inside(element, &["pre", "code"])
                || !BOILERPLATE.is_match(&text)
            {
                continue;
            }
            let mut outer = element;
            while next(outer).is_none() {
                match self.around(outer) {
                    Some(above) => outer = above,
                    None => break,
                }
            }
            let at = full.find(&raw_text(outer)).unwrap_or(0);
            if length(&full[..at]) >= 200 {
                let outer = outer.id();
                self.remove_from(outer, "sentence that ends the text");
            } else if outer.id() != node && next(element).is_none() {
                self.remove(node, "sentence that ends the text");
            }
        }
    }

    fn related_sections(&mut self) {
        for node in self.page.find("h2, h3, h4, h5, h6") {
            let Some(heading) = self.still(node) else {
                continue;
            };
            let title = text(heading);
            let is_sign_up = SIGN_UP.is_match(&title);
            let is_related = is_sign_up || RELATED.is_match(&title);
            if !is_related || self.before(&title).is_none_or(|before| before < 500) {
                continue;
            }
            let section = self.section(heading);
            let is_alone = section == node;
            if self.page.get(section).is_some_and(has_prose_after) {
                if !is_alone {
                    self.remove(section, "related articles inside of the text");
                }
                continue;
            }
            if is_alone && !is_sign_up {
                continue;
            }
            if is_alone {
                self.remove_after(node);
                self.remove(node, "sign-up");
            } else {
                self.remove_thin_section_before(section);
                self.remove_from(section, "related articles");
            }
            return;
        }
    }

    fn related_introductions(&mut self) {
        pattern!(MORE, r"(?i)^for more (?:on|about)\b");
        for node in self.page.find("p") {
            let Some(paragraph) = self.still(node) else {
                continue;
            };
            let text = text(paragraph);
            if MORE.is_match(&text) && count_words(&text) <= 20 && !has(paragraph, CONTENT) {
                self.remove(node, "introduces related articles");
            }
        }
    }

    /// Cards for related articles whose heading is gone or missing.
    fn related_cards(&mut self) {
        let total = count_words(&self.content);
        for node in self.page.find("div, ul, ol") {
            let Some(grid) = self.still(node) else {
                continue;
            };
            if grid.select(css("img, picture")).nth(1).is_none() {
                continue;
            }
            let children: Vec<_> = grid.child_elements().collect();
            let is_card = |child: &&ElementRef<'_>| {
                has(**child, "img, picture") && has(**child, "h2, h3, h4, a[href]")
            };
            let cards = children.iter().filter(is_card).count();
            if children.len() < 2 || cards < 2 || cards * 10 < children.len() * 7 {
                continue;
            }
            let start: String = text(children[0]).chars().take(30).collect();
            let follows_text = if length(&start) >= 5 {
                self.before(&start).is_some_and(|before| before >= 500)
            } else {
                // A gallery has pictures without words too, but no links.
                children.iter().all(|child| has(*child, "a[href]"))
                    && self.prose_words_before(grid) >= 100
            };
            let in_grid = words(grid);
            let section = self.section(grid);
            let is_related = follows_text
                && (total == 0 || in_grid * 10 <= total * 3)
                && section != node
                && self.page.get(section).is_some_and(|section| {
                    words(section) <= in_grid * 2 + 15 && !has_prose_after(section)
                });
            if is_related {
                self.remove_thin_section_before(section);
                self.remove_after(section);
                self.remove(section, "cards for related articles");
                return;
            }
        }
    }

    fn prose_words_before(&self, element: ElementRef<'_>) -> usize {
        let paragraphs = self.page.find("p").into_iter();
        let before = paragraphs.filter(|node| is_before(self.page.html, *node, element.id()));
        before
            .filter_map(|node| self.page.get(node))
            .map(words)
            .sum()
    }

    fn newsletters(&mut self) {
        pattern!(JOINT, r"([a-z])([A-Z])");
        let is_newsletter = |element: ElementRef<'_>, most: usize| {
            let text = text(element);
            // Text of elements side by side runs together.
            let apart = JOINT.replace_all(&text, "$1 $2").replace(['‘', '’'], "'");
            (2..=most).contains(&count_words(&text))
                && NEWSLETTER.is_match(&apart)
                && !has(element, CONTENT)
        };
        for node in self.page.find("div, section, aside") {
            let block = self
                .still(node)
                .filter(|block| !is_inside(*block, &["pre", "code"]) && is_newsletter(*block, 60));
            let Some(block) = block else {
                continue;
            };
            let most = words(block) * 2 + 15;
            let mut outer = block;
            while let Some(above) = self.around(outer).filter(|above| words(*above) <= most) {
                outer = above;
            }
            let outer = outer.id();
            self.remove(outer, "newsletter");
            break;
        }
        let lists = self.page.find("ul").into_iter();
        let mut lists = lists.filter(|list| {
            self.page
                .still(*list)
                .is_some_and(|list| is_newsletter(list, 30))
        });
        if let Some(list) = lists.next() {
            self.remove(list, "newsletter");
        }
    }

    fn contacts(&mut self) {
        for node in self.page.find("div, section") {
            let Some(block) = self.still(node) else {
                continue;
            };
            let all = text(block);
            let start: String = all.chars().take(60).collect();
            let is_at_end = self.before(&start).is_some_and(|before| {
                length(&self.content).saturating_sub(before + length(&all)) <= 300
            });
            let mut parts = block.select(css("div, span, p, dt, dd, li"));
            let is_contact = (2..=40).contains(&count_words(&all))
                && is_at_end
                && parts.any(|part| CONTACT.is_match(&text(part)))
                && (ADDRESS.is_match(&all) || has(block, r#"a[href^="mailto:"]"#));
            if is_contact {
                let section = self.section(block);
                self.remove(section, "how to reach the writer");
                return;
            }
        }
    }

    fn share_labels(&mut self) {
        // The writer's picture is no content here.
        const NOT_PICTURES: &str = "math, [data-mathml], .katex, .katex-mathml, .katex-display, .MathJax, .MathJax_Display, .MathJax_SVG, mjx-container, pre, code, table, video, blockquote, figure";
        for node in self.page.find("p, span, div") {
            let label = self.still(node).filter(|label| {
                SHARE.is_match(&text(*label))
                    && !is_inside(*label, &["pre", "code"])
                    && !has(*label, "pre, code")
            });
            let Some(mut outer) = label else {
                continue;
            };
            while let Some(above) = self.around(outer).filter(|above| words(*above) <= 15) {
                outer = above;
            }
            if !has(outer, NOT_PICTURES) {
                let outer = outer.id();
                self.remove(outer, "share or writer label");
            }
        }
    }

    fn counters(&mut self) {
        for node in self.page.find("a, p, div, span") {
            let Some(element) = self.still(node) else {
                continue;
            };
            let text = text(element);
            let is_placed = if is_any(element, &["a"]) {
                element.attr("href").is_none_or(str::is_empty)
            } else {
                self.after(&text) <= 200
            };
            let is_counter = COUNTER.is_match(&text)
                && is_placed
                && !is_inside(element, &["pre", "code"])
                && !has(element, "pre, code");
            if is_counter {
                let outer = self.wrapper(element);
                self.remove(outer, "counter");
            }
        }
    }

    /// Links to tags and categories below the text.
    fn tags_below(&mut self) {
        for node in self.page.find("div") {
            let Some(block) = self.still(node) else {
                continue;
            };
            let text = text(block);
            let is_tags = (1..=10).contains(&count_words(&text))
                && !holds_sentence(&text)
                && !has(block, CONTENT)
                && self.content.contains(&text)
                && self.after(&text) <= 300
                && link_share(block, &text) >= 0.8;
            if is_tags {
                self.remove(node, "tags below the text");
            }
        }
    }
}

/// Whether a node comes before another in the page. One around the other does.
fn is_before(html: &Html, node: NodeId, other: NodeId) -> bool {
    let path = |node| {
        let around = std::iter::successors(html.tree.get(node), |node| node.parent());
        let mut path: Vec<_> = around.collect();
        path.reverse();
        path
    };
    let (path, others) = (path(node), path(other));
    if path.first().map(|top| top.id()) != others.first().map(|top| top.id()) {
        return false;
    }
    let apart = path
        .iter()
        .zip(&others)
        .position(|(one, other)| one.id() != other.id());
    match apart {
        Some(at) => path[at]
            .next_siblings()
            .any(|after| after.id() == others[at].id()),
        None => path.len() < others.len(),
    }
}

fn is_details(element: ElementRef<'_>, text: &str, words: usize, has_date: bool) -> bool {
    let mut blocks = element.select(css("p, h1, h2, h3, h4, h5, h6"));
    is_any(element, &["div", "p"])
        && words <= 10
        && (has_date || AGO.is_match(text))
        && !LABEL.is_match(text)
        && !holds_sentence(text)
        && !blocks.any(|block| page::words(block) > 8)
}

/// A picture and the name of a category, both links.
fn is_badge(element: ElementRef<'_>, text: &str, words: usize) -> bool {
    is_any(element, &["div"])
        && words <= 5
        && !holds_sentence(text)
        && has(element, "img")
        && link_share(element, text) >= 0.8
}

fn is_only_read_time(element: ElementRef<'_>, text: &str) -> bool {
    pattern!(
        WORDS,
        r"(?i)\b(?:min(?:ute)?s?|read(?:ing)?|time|estimated)\b"
    );
    if !READ_TIME.is_match(text) || has(element, "p, div, section, article") {
        return false;
    }
    let rest = without_date(text);
    let rest = WORDS.replace_all(&rest, "");
    rest.chars()
        .all(|c| c.is_whitespace() || "/|·•—–-,:.".contains(c))
}

/// A name of up to four words and a date.
fn is_dated_byline(text: &str, words: usize) -> bool {
    pattern!(BY_OR_MARK, r"(?i)\bby\b|[/|·•—–\-,]+");
    let rest = without_date(text);
    let rest = BY_OR_MARK.replace_all(&rest, "");
    let names: Vec<_> = rest.split_whitespace().collect();
    (2..=10).contains(&words)
        && !LABEL.is_match(text)
        && (1..=4).contains(&names.len())
        && names
            .iter()
            .all(|name| name.starts_with(char::is_uppercase))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dom;

    const PROSE: &str = "<p>Ink dries slowly on cold days, and nobody has worked out why it does, though many have tried and written long books about it over the years.</p>";

    fn cleaned(before: &str, after: &str) -> String {
        let html = format!("<article>{before}{}{after}</article>", PROSE.repeat(16));
        let mut html = Html::parse_document(&html);
        let main = html.select(css("article")).next().map(|main| main.id());
        let main = main.expect("the page has an article");
        let mut page = Page {
            html: &mut html,
            main,
            removals: None,
        };
        let about = Metadata {
            title: Some("How ink dries".to_string()),
            ..Metadata::default()
        };
        remove_by_pattern(&mut page, Some("https://example.com/blog/ink"), &about);
        dom::inner_html(&html, main).replace(PROSE, "")
    }

    #[test]
    fn details_above_the_text_go() {
        for details in [
            "<div>May 4, 2024</div>",
            "<p><span>By Ann Lee</span></p>",
            "<div><span>Ann Lee</span> · <time>May 4, 2024</time></div>",
            "<span>5 min read</span>",
            "<div>How ink dries</div>",
            r#"<ul><li><a href="/">Home</a></li><li>Ink</li></ul>"#,
            r#"<p><a href="/blog/">Back to the blog</a></p>"#,
            r##"<h2>Contents</h2><ul><li><a href="#a">A</a></li><li><a href="#b">B</a></li><li><a href="#c">C</a></li></ul><hr>"##,
        ] {
            assert_eq!(cleaned(details, ""), "", "{details}");
        }
    }

    #[test]
    fn what_follows_the_text_goes() {
        for ending in [
            "<div><h2>Related articles</h2><p>Another one</p></div>",
            "<p>© 2024 The Paper</p><p>All of it</p>",
            "<div>Subscribe to our newsletter</div>",
            "<p>12 Comments</p>",
            r#"<div><a href="/tag/nibs">Nibs</a></div>"#,
            r#"<h3>Our picks</h3><ul><li><a href="https://shop.example/a">Pen</a></li><li><a href="https://shop.example/b">Ink</a></li></ul>"#,
        ] {
            assert_eq!(cleaned("", ending), "", "{ending}");
        }
    }

    #[test]
    fn content_that_looks_a_little_like_clutter_stays() {
        for content in [
            "<p>Published: May 4, 2024</p>",
            "<h2>Steps</h2><ul><li>Shake</li><li>Pour</li></ul>",
            "<p>Choose one of these:</p><ul><li>Red</li><li>Blue</li></ul>",
            "<table><tbody><tr><td><ul><li>Red</li><li>Blue</li></ul></td></tr></tbody></table>",
            "<figure><img src=\"a.png\"></figure>",
        ] {
            assert_eq!(cleaned(content, ""), content);
        }
        let dates = "<p>It was dry by <time>May 4, 2024</time> at last.</p>";
        assert_eq!(cleaned("", dates), dates);
    }

    #[test]
    fn related_articles_between_paragraphs_leave_the_rest() {
        let after = format!(
            "<div><h3>See also</h3><p>Another one</p></div>{PROSE}<p>The end is here at last.</p>"
        );
        assert_eq!(cleaned("", &after), "<p>The end is here at last.</p>");
    }
}
