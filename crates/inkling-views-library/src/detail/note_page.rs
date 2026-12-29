//! A note read as the page it was written as: headings, lists and to-dos that tick.

use super::source_actions::open_link;
use inkling_app_state::{InklingApp, task_markers};
use inkling_protocol::LibraryCard;
use inkling_rune_kit::InklingTokens;
use rune::{El, col, el, text};
use rune_kit::{Kit, Markdown};

/// The note's words without a second copy of its title, each line kept on its own.
fn as_written(body: &str, title: &str) -> String {
    let mut lines = body.lines().peekable();
    if lines
        .peek()
        .and_then(|first| first.strip_prefix("# "))
        .is_some_and(|heading| heading.trim() == title)
    {
        lines.next();
    }
    let mut shown = String::with_capacity(body.len());
    let mut fenced = false;
    while let Some(line) = lines.next() {
        shown.push_str(line);
        let fence = line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~");
        fenced ^= fence;
        // Markdown runs neighboring lines together; a note keeps the breaks typed into it.
        let followed = lines.peek().is_some_and(|next| !next.trim().is_empty());
        if !fenced && !fence && !line.trim().is_empty() && followed {
            shown.push_str("  ");
        }
        shown.push('\n');
    }
    shown
}

pub(super) fn note_page(s: &InklingApp, card: &LibraryCard, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let title = card.title.as_deref().unwrap_or_default().trim();
    let shown = as_written(&s.detail_body.text, title);
    let source = shown.clone();
    let words = Markdown::new(&shown)
        .selectable(true)
        .on_link_tx(|app: &mut InklingApp, url, tx| {
            if url.starts_with("http://") || url.starts_with("https://") {
                open_link(app, tx, url);
            }
        })
        .on_task(move |app: &mut InklingApp, _, offset, checked| {
            // The page adds spaces to lines, so the to-do is found by its place in line.
            if let Some(nth) = task_markers(&source).position(|at| at == offset) {
                app.set_note_task(nth, checked);
            }
        });
    let mut page = col()
        .w_full()
        .max_w(s.settings.reader_width.max_width())
        .min_w(0.0)
        .gap(16.0);
    if !title.is_empty() {
        page = page.child(
            text(title.to_owned())
                .font(inkling_rune_kit::sized(k.ty.body_medium, 26.0))
                .color(t.ink_strong)
                .wrap(),
        );
    }
    col()
        .key("detail-note-page")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec::default())
        .items_center()
        .px(40.0)
        .pt(28.0)
        .pb(48.0)
        .child(page.child(el().w_full().child(words.build(k))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_keeps_its_lines_and_drops_a_repeated_title() {
        assert_eq!(
            as_written(
                "# Joinery\n\nTung oil\nThen wax\n\n```\na\nb\n```",
                "Joinery"
            ),
            "\nTung oil  \nThen wax\n\n```\na\nb\n```\n"
        );
    }
}
