//! How many cards of each kind the library shows, by the rules of
//! `packages/ingestion/src/item-kind.ts` and `video-links.ts`.

use crate::cards::{failed, Reply};
use crate::database::Library;
use crate::page;
use serde_json::json;

/// `ITEM_KINDS` in `packages/contracts/src/item-kinds.ts`, in its order.
const KINDS: [&str; 9] = [
    "Article", "Image", "Note", "PDF", "Quote", "Video", "Post", "Book", "File",
];

/// The kind a card shows for a stored `kind`, including the older spellings.
pub fn shown(kind: &str, source_url: Option<&str>, is_x_post: bool) -> &'static str {
    if is_x_post {
        return "Post";
    }
    match kind.to_lowercase().as_str() {
        "article" | "url" if source_url.is_some_and(|url| page::video(url).is_some()) => "Video",
        "article" | "url" => "Article",
        "image" => "Image",
        "quote" => "Quote",
        "pdf" => "PDF",
        "video" | "embed" => "Video",
        "post" | "tweet" => "Post",
        "book" => "Book",
        "file" => "File",
        _ => "Note",
    }
}

/// 1 for an X post, which shows as a Post card whatever its stored kind.
pub const IS_X_POST: &str = "CASE WHEN NOT json_valid(metadata) THEN 0
  WHEN json_extract(metadata, '$.social.provider') = 'x'
    AND json_type(metadata, '$.social.postUrl') = 'text'
    AND json_extract(metadata, '$.social.postUrl') <> ''
    AND json_type(metadata, '$.social.postId') = 'text'
    AND json_extract(metadata, '$.social.postId') <> '' THEN 1
  ELSE 0 END";

pub fn counts(library: &Library) -> Reply {
    let mut totals = KINDS.map(|kind| (kind, 0));
    let mut statement = library
        .connection
        .prepare_cached(&format!(
            "SELECT kind, CASE WHEN lower(kind) IN ('article', 'url') THEN source_url END,
             {IS_X_POST}, COUNT(*) FROM items WHERE archived = 0 GROUP BY 1, 2, 3"
        ))
        .map_err(failed)?;
    let rows = statement
        .query_map([], |row| {
            let kind: String = row.get(0)?;
            let source_url: Option<String> = row.get(1)?;
            let shown = shown(&kind, source_url.as_deref(), row.get(2)?);
            Ok((shown, row.get::<_, i64>(3)?))
        })
        .map_err(failed)?;
    for row in rows {
        let (shown, count) = row.map_err(failed)?;
        if let Some((_, total)) = totals.iter_mut().find(|(kind, _)| *kind == shown) {
            *total += count;
        }
    }
    // Largest first; the sort keeps equal counts in the order above.
    totals.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    Ok(totals
        .into_iter()
        .filter(|(_, count)| *count > 0)
        .map(|(kind, count)| json!({ "kind": kind, "count": count }))
        .collect())
}
