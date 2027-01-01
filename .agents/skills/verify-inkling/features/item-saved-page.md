# Saved pages

A saved item without a richer stage opens as what was saved rather than as an empty note editor. A post opens as its post. An article or link without extracted Reader content, a book, a file, and a PDF or video row with no saved file reference open as a saved page. The page can show its kept picture, source and kind line, title, nonduplicate description, and body as selectable read-only Markdown. Web links in that body are host open requests, not in-page navigation. Only post body text not already represented by the post card is repeated underneath. The Edit toggle still round-trips to the title/body editor and back.

## User path

- Open a post, link, book, file, or PDF/video card with no saved file reference. The saved-page root is `detail-saved-page`.
- Click `detail-reader-toggle` to edit, then click it again to return.

## Prove it live

The interactive demo fixture round-trips posts, books, PDFs, videos, and files into other kinds, so it is not valid free-form proof of their saved-page presentation. Do not use it as proof that those kinds open as empty editors.

1. Run the focused Runtime test below for kind coverage and toggle round-trips.
2. If a future fixture preserves these rows and assets, open a saved link and a post live. Inspect source/title/body composition, post pictures, no duplicated captured quote/link/poll text, and the Edit round-trip. Snapshot and audit.
3. For body links, keep proof in Runtime tests that capture host open requests. Do not open a real browser.

## Automated coverage

- `cargo test -p inkling-app --test saved_page`: posts, articles, videos, PDFs, files, and books open on `detail-saved-page` when no richer stage applies, then round-trip through the editor.
- `crates/inkling-views-library/src/detail/saved_page.rs` unit tests cover which post body text is repeated underneath.
- `cargo test -p inkling-app --test post_cards` covers the post card composition reused by the page.
- There is no dedicated current static scene for a saved page or post detail; say so when changing its visual presentation.

## Left out

Extraction quality, picture download, post metadata completeness, and real browser opening are backend or host integration. The saved page proves presentation of what the library already holds.
