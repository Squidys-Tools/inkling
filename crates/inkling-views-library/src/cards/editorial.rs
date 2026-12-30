//! Text-first editorial card bodies matching Inkling's paper-in-pocket, quote, book, and post craft.

use inkling_app_state::Pictures;
use inkling_protocol::{ItemKind, LibraryCard};
use inkling_rune_kit::{InklingTokens, icons, kind_label};
use rune::{El, col, el, icon, row, text};
use rune_kit::Kit;
use serde_json::Value;

use super::picture::{
    book_cover_size, kept_picture, own_file, picture_frame_rounded, post_picture_grid,
};
use super::{CARD_WIDTH, LINK_PICTURE_HEIGHT, QUOTE_PICTURE_HEIGHT, card_title, excerpt};

/// Paper sheet rising out of a dark pocket backdrop (Note, Article, PDF, File, Video-without-poster).
pub(super) fn paper_pocket_card(
    kind: ItemKind,
    footnote: Option<String>,
    title: &str,
    excerpt: &str,
    extension: Option<&str>,
    t: &InklingTokens,
    k: &Kit,
) -> El {
    let hue = t.kind.for_kind(kind);
    let mut head = row()
        .w_full()
        .items_center()
        .justify_between()
        .gap(8.0)
        .child(
            row()
                .items_center()
                .gap(6.0)
                .child(el().size(5.0, 5.0).radius(2.5).fill(hue))
                .child(
                    text(kind_label(kind).to_uppercase())
                        .font(inkling_rune_kit::sized(k.ty.mono, 10.0).tracking(0.08))
                        .color(t.muted),
                ),
        );
    if let Some(foot) = footnote.filter(|f| !f.is_empty()) {
        head = head.child(
            text(foot.to_uppercase())
                .font(inkling_rune_kit::sized(k.ty.mono, 10.0).tracking(0.06))
                .color(t.faint),
        );
    }

    let mut sheet = col()
        .w_full()
        .fill(t.card.paper)
        .border_sides([1.0, 1.0, 0.0, 1.0], t.card.paper_edge)
        .radius(8.0)
        .px(16.0)
        .pt(14.0)
        .pb(20.0)
        .gap(9.0)
        .child(head)
        .child(
            text(title.to_owned())
                .font(inkling_rune_kit::sized(k.ty.body_medium, 15.5))
                .color(t.ink_strong)
                .wrap(),
        );

    if !excerpt.trim().is_empty() {
        sheet = sheet.child(
            text(excerpt.to_owned())
                .font(inkling_rune_kit::sized(k.ty.ui, 12.5))
                .color(t.muted)
                .wrap(),
        );
    } else if let Some(ext) = extension {
        sheet = sheet.child(
            el().pt(18.0).child(
                text(format!(".{ext}"))
                    .font(inkling_rune_kit::sized(k.ty.body_medium, 24.0))
                    .color(t.muted),
            ),
        );
    }

    col()
        .w_full()
        .fill(t.card.paper_back)
        .px(14.0)
        .pt(22.0)
        .pb(0.0)
        .child(sheet)
}

pub(super) fn quote_card_body(quote: &str, attribution: &str, t: &InklingTokens, k: &Kit) -> El {
    let trimmed = quote.trim();
    let display_quote = if trimmed.starts_with('“') || trimmed.starts_with('"') {
        trimmed.to_owned()
    } else {
        format!("“{trimmed}”")
    };
    let mut card = col()
        .w_full()
        .px(22.0)
        .pt(16.0)
        .pb(20.0)
        .gap(10.0)
        .child(
            text("“")
                .font(inkling_rune_kit::sized(k.ty.body_medium, 44.0))
                .color(t.card.quote_mark),
        )
        .child(
            text(display_quote)
                .font(inkling_rune_kit::sized(k.ty.body_medium, 16.0))
                .color(t.card.quote_text)
                .wrap(),
        );

    let attr = attribution.trim();
    if !attr.is_empty() {
        let attr_line = if attr.starts_with('—') || attr.starts_with('-') {
            attr.to_owned()
        } else {
            format!("— {attr}")
        };
        card = card
            .child(
                row()
                    .w_full()
                    .justify_end()
                    .pt(10.0)
                    .child(el().w(76.0).h(1.0).fill(t.card.quote_rule)),
            )
            .child(
                row().w_full().justify_end().child(
                    text(attr_line)
                        .font(inkling_rune_kit::sized(k.ty.mono, 10.5))
                        .color(t.card.quote_kicker),
                ),
            );
    }
    card
}

/// How tall a book stands on its card.
const BOOK_HEIGHT: f32 = 216.0;

/// The book's own cover, or a cloth one with its title and author.
pub(super) fn book_card_body(
    card: &LibraryCard,
    pictures: &Pictures,
    title: &str,
    t: &InklingTokens,
    k: &Kit,
) -> El {
    let cover = match book_cover_size(card, BOOK_HEIGHT) {
        Some([width, height]) => el().w(width).h(height).child(picture_frame_rounded(
            card,
            pictures,
            height,
            6.0,
            None,
            cloth_cover(card, title, t, k),
        )),
        None => cloth_cover(card, title, t, k),
    };

    col()
        .w_full()
        .fill(t.card.paper_back)
        .px(24.0)
        .py(22.0)
        .items_center()
        .child(cover)
}

fn cloth_cover(card: &LibraryCard, title: &str, t: &InklingTokens, k: &Kit) -> El {
    let author = card
        .metadata
        .author
        .as_ref()
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    let cloth = match title.len() % 5 {
        0 => t.book.cloth_rust,
        1 => t.book.cloth_teal,
        2 => t.book.cloth_navy,
        3 => t.book.cloth_olive,
        _ => t.book.cloth_plum,
    };
    row()
        .w(158.0)
        .h(BOOK_HEIGHT)
        .radius(6.0)
        .fill(cloth)
        .border(1.0, t.card.paper_edge)
        .clip_rounded(6.0)
        // Spine groove and hinge hairline.
        .child(el().w(10.0).h_full().fill(t.scrim))
        .child(el().w(1.0).h_full().fill(t.card.paper_edge))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .px(14.0)
                .py(18.0)
                .items_center()
                .justify_between()
                .child(
                    col()
                        .w_full()
                        .items_center()
                        .gap(10.0)
                        .child(
                            text(title.to_owned())
                                .font(inkling_rune_kit::sized(k.ty.body_medium, 16.0))
                                .color(t.book.foil)
                                .wrap(),
                        )
                        .child(el().w(28.0).h(1.0).fill(t.book.foil)),
                )
                .child(
                    text(author.to_owned())
                        .font(inkling_rune_kit::sized(k.ty.mono, 9.5).tracking(0.06))
                        .color(t.book.foil)
                        .wrap(),
                ),
        )
        // Cream page block fore-edge.
        .child(el().w(4.0).h_full().fill(t.book.page))
}

pub(super) fn note_card_body(
    title: &str,
    desc: &str,
    words: Option<&str>,
    t: &InklingTokens,
    k: &Kit,
) -> El {
    let body = words
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .unwrap_or(desc);
    let count = body.split_whitespace().count();
    let footnote = (count > 0).then(|| {
        if count == 1 {
            "1 word".to_owned()
        } else {
            format!("{count} words")
        }
    });
    let excerpt = if desc.trim().is_empty() { body } else { desc };
    paper_pocket_card(ItemKind::Note, footnote, title, excerpt, None, t, k)
}

/// Who wrote a post and what it says, from what was read off the post itself.
struct Byline {
    author: String,
    under: String,
    lead: String,
    below: String,
}

/// `whole` keeps the post's own words even under a title someone else gave it.
fn byline(card: &LibraryCard, title: &str, desc: &str, source: &str, whole: bool) -> Byline {
    let said = |key: &str| {
        card.metadata
            .social
            .as_ref()?
            .get(key)?
            .as_str()
            .filter(|value| !value.is_empty())
    };
    // A title such as `@name: words` carries the author for posts that were not read.
    let (handle, rest) = match title.split_once(':') {
        Some((h, rest)) if h.starts_with('@') && !h.contains(' ') => (Some(h), rest.trim_start()),
        _ => (None, title),
    };
    let author = said("authorName")
        .or_else(|| handle.map(|h| h.trim_start_matches('@')))
        .unwrap_or(if source.is_empty() { "Post" } else { source })
        .to_owned();
    let under = said("authorHandle").map_or_else(
        || handle.unwrap_or(source).to_owned(),
        |name| format!("@{name}"),
    );
    // The post's words stand in for the title it was given, never for one someone wrote.
    let given = said("authorName").map_or_else(|| "X post".to_owned(), |n| format!("{n}'s post"));
    let lead = said("text")
        .filter(|_| title == given)
        .unwrap_or(rest)
        .to_owned();
    let mut below = if desc.trim() == lead.trim() {
        String::new()
    } else {
        desc.trim().to_owned()
    };
    if whole
        && let Some(words) = said("text").map(str::trim)
        && !lead.contains(words)
        && !below.contains(words)
    {
        if !below.is_empty() {
            below.push_str("\n\n");
        }
        below.push_str(words);
    }
    Byline {
        author,
        under,
        lead,
        below,
    }
}

/// A post's words and what it quotes and links to. The open item asks for it `whole`.
pub(super) fn post_card_body(
    card: &LibraryCard,
    pictures: &Pictures,
    whole: bool,
    t: &InklingTokens,
    k: &Kit,
) -> El {
    let title = card_title(card);
    let desc = card.description.as_deref().unwrap_or("");
    let source = card.source_label.as_deref().unwrap_or("");
    let Byline {
        author,
        under,
        lead,
        below,
    } = byline(card, title, desc, source, whole);
    let initial = author
        .chars()
        .next()
        .map_or_else(|| "P".to_owned(), |c| c.to_uppercase().to_string());

    let saved = card;
    let card_social = saved.metadata.social.as_ref();
    let mut card = col()
        .w_full()
        .px(16.0)
        .py(16.0)
        .gap(10.0)
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .gap(8.0)
                .child(
                    row()
                        .items_center()
                        .gap(9.0)
                        .min_w(0.0)
                        .child(avatar(saved, pictures, k).unwrap_or_else(|| {
                            row()
                                .size(28.0, 28.0)
                                .radius(14.0)
                                .center()
                                .fill(t.hover)
                                .border(1.0, t.border)
                                .child(
                                    text(initial)
                                        .font(inkling_rune_kit::sized(k.ty.small_medium, 11.5))
                                        .color(t.ink_strong),
                                )
                        }))
                        .child(
                            col()
                                .gap(1.0)
                                .min_w(0.0)
                                .child(
                                    row()
                                        .items_center()
                                        .gap(4.0)
                                        .child(
                                            text(author)
                                                .font(inkling_rune_kit::sized(k.ty.ui_medium, 13.0))
                                                .color(t.ink_strong),
                                        )
                                        .children(verified_mark(card_social, t)),
                                )
                                .child(
                                    text(under)
                                        .font(inkling_rune_kit::sized(k.ty.small, 11.0))
                                        .color(t.muted),
                                ),
                        ),
                )
                .child(
                    text("𝕏")
                        .font(inkling_rune_kit::sized(k.ty.ui_medium, 13.0))
                        .color(t.muted),
                ),
        )
        .children(replying_to(card_social).map(|to| {
            text(to)
                .font(inkling_rune_kit::sized(k.ty.small, 11.5))
                .color(t.muted)
        }))
        .child(
            text(lead)
                .font(inkling_rune_kit::sized(k.ty.ui, 13.5))
                .color(t.ink)
                .wrap(),
        );

    if !below.is_empty() {
        card = card.child(
            text(below)
                .font(inkling_rune_kit::sized(k.ty.small, 12.5))
                .color(t.ink_soft)
                .wrap(),
        );
    }
    card.children(link_preview(saved, pictures, t, k))
        .children(quoted(saved, pictures, whole, t, k))
        .children(poll(card_social, t, k))
}

/// Small and in ink: it says the account is verified without drawing X's colors.
fn verified_mark(author: Option<&Value>, t: &InklingTokens) -> Option<El> {
    let kind = author?.get("verified")?.as_str()?;
    matches!(kind, "blue" | "business" | "government").then(|| {
        row()
            .size(12.0, 12.0)
            .radius(6.0)
            .center()
            .fill(t.ink_soft)
            .role("img")
            .label("Verified account")
            .child(icon(&icons::CHECK, 8.0).color(t.surface))
    })
}

/// The author's profile picture: round, or square for a business.
fn avatar(card: &LibraryCard, pictures: &Pictures, k: &Kit) -> Option<El> {
    let social = card.metadata.social.as_ref()?;
    let path = own_file(card, social.get("avatarPath"))?;
    let radius = if social["squareAvatar"] == true {
        6.0
    } else {
        14.0
    };
    let picture = kept_picture(path, pictures, [28.0, 28.0], radius, k);
    Some(el().w(28.0).min_w(28.0).child(picture))
}

fn replying_to(social: Option<&Value>) -> Option<String> {
    let handle = social?.get("replyTo")?["handle"].as_str()?;
    Some(format!("Replying to @{handle}"))
}

/// The preview of the page a post links to.
fn link_preview(card: &LibraryCard, pictures: &Pictures, t: &InklingTokens, k: &Kit) -> Option<El> {
    let link = card.metadata.social.as_ref()?.get("linkCard")?;
    let said = |key: &str| link[key].as_str().filter(|value| !value.is_empty());
    let said_in = |words: &str, font, color| {
        text(excerpt(words))
            .font(inkling_rune_kit::sized(font, 12.0))
            .color(color)
            .wrap()
    };
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .px(10.0)
        .py(8.0)
        .gap(2.0)
        .children(said("domain").map(|domain| said_in(domain, k.ty.small, t.muted)))
        .children(said("title").map(|title| said_in(title, k.ty.ui_medium, t.ink_strong)))
        .children(said("description").map(|about| said_in(about, k.ty.small, t.ink_soft)));
    let picture = own_file(card, link.get("imagePath"));
    let preview = col().w_full().radius(8.0).border(1.0, t.border);
    Some(match picture {
        Some(path) if link["large"] == true => preview
            .child(kept_picture(
                path,
                pictures,
                [CARD_WIDTH, LINK_PICTURE_HEIGHT],
                8.0,
                k,
            ))
            .child(words),
        Some(path) => preview.child(
            row()
                .w_full()
                .items_center()
                .child(el().w(80.0).min_w(80.0).pl(8.0).py(8.0).child(kept_picture(
                    path,
                    pictures,
                    [72.0, 72.0],
                    8.0,
                    k,
                )))
                .child(words),
        ),
        None => preview.child(words),
    })
}

/// The post a post quotes, in a box of its own.
fn quoted(
    card: &LibraryCard,
    pictures: &Pictures,
    whole: bool,
    t: &InklingTokens,
    k: &Kit,
) -> Option<El> {
    let quote = card.metadata.social.as_ref()?.get("quote")?;
    let said = |key: &str| quote[key].as_str().filter(|value| !value.is_empty());
    let who = said("authorName")
        .map(ToOwned::to_owned)
        .or_else(|| said("authorHandle").map(|handle| format!("@{handle}")));
    Some(
        col()
            .w_full()
            .px(10.0)
            .py(8.0)
            .gap(3.0)
            .radius(8.0)
            .border(1.0, t.border)
            .children(who.map(|who| {
                row()
                    .items_center()
                    .gap(4.0)
                    .child(
                        text(who)
                            .font(inkling_rune_kit::sized(k.ty.ui_medium, 12.0))
                            .color(t.ink_strong),
                    )
                    .children(verified_mark(Some(quote), t))
            }))
            .child(
                text(if whole {
                    said("text")?.to_owned()
                } else {
                    excerpt(said("text")?)
                })
                .font(inkling_rune_kit::sized(k.ty.small, 12.0))
                .color(t.ink_soft)
                .wrap(),
            )
            .children(post_picture_grid(
                card,
                quote.get("media"),
                pictures,
                [CARD_WIDTH, QUOTE_PICTURE_HEIGHT],
                k,
            )),
    )
}

/// A post's poll choices. An imported library keeps them a level further down.
pub(super) fn poll_choices(social: Option<&Value>) -> Option<&Vec<Value>> {
    let poll = social?.get("poll")?;
    poll.as_array().or_else(|| poll.get("choices")?.as_array())
}

/// A poll's choices, each with its share of the votes once anyone has voted.
fn poll(social: Option<&Value>, t: &InklingTokens, k: &Kit) -> Option<El> {
    let choices = poll_choices(social)?;
    let votes = |choice: &Value| choice["votes"].as_u64().unwrap_or(0);
    let all: u64 = choices.iter().map(votes).sum();
    let rows = choices.iter().filter_map(|choice| {
        let label = choice["label"].as_str()?.to_owned();
        let share = (votes(choice) * 100 + all / 2).checked_div(all);
        Some(
            row()
                .w_full()
                .justify_between()
                .gap(8.0)
                .px(10.0)
                .py(5.0)
                .radius(6.0)
                .fill(t.hover)
                .child(
                    text(label)
                        .font(inkling_rune_kit::sized(k.ty.small, 12.0))
                        .color(t.ink)
                        .min_w(0.0),
                )
                .children(share.map(|share| {
                    text(format!("{share}%"))
                        .font(inkling_rune_kit::sized(k.ty.small_medium, 12.0))
                        .color(t.muted)
                })),
        )
    });
    Some(col().w_full().gap(4.0).children(rows))
}

pub(super) fn article_card_body(
    card: &LibraryCard,
    title: &str,
    desc: &str,
    source: &str,
    t: &InklingTokens,
    k: &Kit,
) -> El {
    let footnote = card
        .metadata
        .reading_minutes
        .as_ref()
        .and_then(serde_json::Value::as_u64)
        .map(|mins| format!("{mins} min read"))
        .or_else(|| (!source.is_empty()).then(|| source.to_owned()));
    paper_pocket_card(ItemKind::Article, footnote, title, desc, None, t, k)
}
