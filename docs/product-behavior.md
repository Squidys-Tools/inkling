# Product behavior

## Product principles

- Capture must be faster than deciding where something belongs.
- Search is the primary organizing system.
- Every saved item should receive a visual treatment appropriate to its content.
- AI classification is invisible implementation detail.
- Do not provide confidence scores or AI-management workflows.
- There are no tags. A word worth finding goes in an item's title or note, and Spaces are available for intentional projects, not required maintenance.
- Local processing is explained during onboarding and settings, not repeatedly in the main interface.
- User-authored notes and content must never be silently rewritten by AI.
- When AI processing fails, search falls back to metadata and text.
- Processing runs after capture, and the app stays usable while it is incomplete.
- The library should encourage rediscovery, not only storage.

## Capture behavior

### URL capture

When a user pastes or saves a URL, the item and its card appear at once, titled with the domain unless the capture supplied a title. A video link shows as a video card from the start. A background job then fetches the page, extracts the article, sanitizes it, and stores its text, author, date, images and safe embeds; an X post link becomes a post card once that job has run. A post's avatar, photos, video and GIF posters, quoted post and link card pictures are downloaded into the library, and its card shows only those copies, so it still looks whole offline or after the post is deleted; a picture that could not be downloaded is left off the card rather than loaded from X. Any other saved page's card picture and up to 24 of its article's images (5 MB each, 40 MB in all) are downloaded the same way, so the card and the reader still show them offline or after the page is gone; a picture that could not be downloaded still loads from the page. The page's title replaces the domain unless the user renamed the card first, and a description the user wrote is kept.

If extraction fails, retain the URL, title, domain, and any metadata that was successfully found.

### Image capture

Images can be added by file picker, drag-and-drop into the main library grid view, clipboard, screenshot capture, or the Chrome extension.

[extension/README.md](../extension/README.md) describes the Chrome extension's popup and right-click menu. The popup draws its preview with the library's own card components, and a title left blank there lets the app take the page's own. The app downloads a saved image itself; if that fails, it keeps the page instead.

Background jobs read an image's text with OCR, measure its colors for the item view's palette and for search by color, and embed it for semantic and similar-image search. None of this is shown as AI output.

### Saving something again

Capturing a page the library already has, the same file, or a near-identical image (a re-encoded or resized copy, not an edited or recolored one) saves nothing new: the existing item opens, untouched, and a regular Space the capture was aimed at gains it. Pages match on the URL without its scheme, default port, trailing slash, fragment, parameter order or tracking parameters. An archived match counts too: capturing it again restores it from the archive and opens it. Notes and quotes never match. Files and images saved before this behavior existed are matched only by their URL, never by their contents.

### Notes and quotes

A quick note opens at once and stays lightweight. Opening a saved note opens its item view like any other card; Edit note there opens its text as a page, edited in place and written only on Save.

A quote keeps its source URL when it has one and shows as a quote card.

## Card types

The card kinds are the `ItemKind` values in `packages/ingestion/src/item-kind.ts`, which `apps/renderer/src/library/cardModel.ts` re-exports:

- Article, which also covers general web pages
- Image, which also covers screenshots
- PDF
- Video, for links and embeds as well as local files
- Note
- Quote
- Post, for X posts
- Book, for EPUB files and book pages on Goodreads, Open Library, StoryGraph, Bookshop and Amazon, or any page whose schema.org or Open Graph markup says it is a book
- File, for anything else

A book card draws the book as a hardcover. Its cover comes from inside the EPUB, else from the saved page, else from Open Library by ISBN; a picture wider than a cover is passed over as a banner. A book with no cover found gets a cloth cover set with its title and author. Product and Recipe cards are planned.

Each card may show a title, source, preview, date, summary, and relevant metadata. The exact fields depend on the type.

## Search

Search takes plain words, and a few filters. It runs after a pause in typing or on Enter, never on each keystroke. Text matches show at once: titles, descriptions, note and article text, OCR text, domains, and metadata such as authors. Matches by meaning, over text and image embeddings, join them when the query's embedding is ready, so a query finds items that never use its words. Text matches rank first. If the models are unavailable, text search still answers. English color words (red, light blue, navy, black and white) rerank the results: images and screenshots whose measured pixels show those colors, and cards whose own words name them, move above the rest, which stay below in order. The remaining words are searched as text, so "red car" finds cars and lists the red ones first. A query of only colors also brings in the images that show those colors most. Concepts drawn from images and articles, and colors in Smart Spaces, are planned.

Filters narrow text and meaning matches alike, and a query of only filters lists everything they let through, newest first:

- `type:` (or `kind:`) takes a kind, singular or plural, and a few friendly words: `image` (also `photo`, `picture`), `screenshot`, `article` (also `link`, `page`), `note`, `quote`, `pdf`, `video`, `post` (also `tweet`), `book` and `file`. A kind is the one its card shows, so `type:video` includes video links and `type:image` includes screenshots.
- `site:` takes a domain, and covers its subdomains: `site:example.com` finds `blog.example.com`. A domain without a dot names any part of a host, so `site:youtube` finds `m.youtube.com`.
- `date:` takes when an item was saved: `today`, `yesterday`, `this week`, `last week`, `this month`, `last month`, `this year`, `last year`, a month (`march`, `mar`, the latest March that has begun), a month and year (`march 2025`, `2025-03`) or a year. Several words join with hyphens or quotes: `date:last-week`, `date:"last week"`. Weeks start on Monday, in local time. A bare "this week", "last month" or "last year" is a date filter too; "today", "yesterday" and month names stay words unless written after `date:`.

Several values of one filter match any of them; different filters must all match. Case does not matter. A token that does not parse (`type:spreadsheet`) and anything in quotes (`"type:note"`) are searched as words.

In the field, a recognised token becomes a chip once a space or Enter completes it ("● Images ×" for `type:image`), and the words stay text after the chips. The query underneath is the same text, with each chip's token in its canonical spelling (`type:photos` becomes `type:image`), so pasting tokens works and Save as Space saves them. A chip's × removes it and searches again. Backspace in the field with no text turns the last chip back into text to edit.

While the field is focused and holds no words, a panel under it browses the library: a chip per kind it holds (Images, Screenshots, Articles, Notes, Quotes, PDFs, Videos, Posts, Books, Files) and, apart, Today, This week and This month. Choosing one applies it as a chip, shows the matching items at once and puts the panel away; it returns the next time the field is focused, or when the query is empty again. A chip already applied reads as chosen, and choosing it again removes it. One kind and one date can be chosen from the panel at a time.

In a Space, search runs inside that Space: the field starts with an "in" chip naming the Space, and only items the Space shows can match. Backspace in the empty field, once no filter chips are left, or the chip's ×, widens the search to everything and shows Everything, keeping the query. Unfocused, the row under the field says which Space the results come from. Choosing Everything or another Space in the sidebar keeps the query and searches there; choosing the Archive clears it. A search inside a Space offers no Save as Space, because a Smart Space saves only the query. Typing elsewhere, such as in the Archive or an item, goes to Everything.

The item view's Similar section shows images that look like an image, or articles, notes and quotes close in meaning to a text item.

## Spaces

A Space is a collection in the sidebar. Users can create, rename, reorder, recolor and delete Spaces, and deleting a Space never deletes its items. Whether a Space is Smart or Regular is chosen when it is created and does not change afterwards.

### Smart Spaces

A Smart Space saves the search that was in the field when Save as Space was chosen, and runs it each time it loads, matching items the way search does, filters included: `type:note tea` keeps collecting notes about tea, and `date:this-week` always means the current week. Its stored query can also hold an item kind apart from its text, which no control in the app sets. Removing an item from a Smart Space excludes it there; the item's right-click menu then offers to allow it back in.

A Smart Space with no item kind filter whose search text names only photo subjects, or with no filters at all whose name does ("Cats", "Photos of dogs and horses"), shows images of those subjects instead of everything. The subjects are cat, dog, bird, horse, car, bicycle, flower, tree, mountain and beach, in English, with their plurals and a few synonyms (kitten, puppy, bike, pony). Each analyzed image is labelled by the nearest of these, a screenshot, or about ninety other common subjects, so a lion or a screenshot of a chat about cats stays out; close look-alikes such as a truck for a car can still get in. An image that is not analyzed yet, or every image while the search model cannot answer (not downloaded yet, or the worker busy), counts when its title, description or OCR text name a subject; the preview, which has no image model, always works this way. Any other name leaves an unfiltered Smart Space listing everything, and the saved query never changes.

### Regular Spaces

Regular Spaces hold items the user adds by hand, from the item view's Keep in a Space button or a card's right-click menu. The item view lists the Regular Spaces an item is in.

Archiving an item hides it from a Regular Space without removing it, so restoring the item returns it to the Space it was filed in. Deleting an item for good removes it from every Space.

## Item view

Opening a card grows it into the library frame, and the item view replaces the library until it closes. The library stays where it was underneath, so closing flies the item back into its card.

- The item's media sits on a dotted stage. Images zoom and pan, and show their pixels when zoomed far in.
- An inspector on the right holds the title, note, Spaces and details. It is one page: Info fills the first screen and Similar follows below it, reached by scrolling or from the Info and Similar buttons above. An image's color palette stays pinned while the page scrolls.
- An action bar files the item in a Regular Space, opens the original, shows a file in its folder, and archives it. An archived item can be restored or deleted for good.
- The view closes only from Close or Escape. Mouse side buttons and Alt+Left/Right step back and forward through opened items.

## Reading and writing

Articles open in a distraction-free reader with clean typography, images, headings and links, code blocks, footnotes where available, safe supported video embeds, and an original source link at the bottom.

A note's page is a sparse writing view with headings, bold text, links and interactive todos, in a WYSIWYG Markdown editor.

## Onboarding

The first-run welcome, which Settings → General can show again, explains that:

- The library is local-first.
- Search, including reading text in images, runs on the device.
- inkling goes online to fetch the links the user saves.
- The user can export a full copy of the library.

## Explicit non-goals

The first releases should not include social feeds, likes, public profiles, collaboration, complex project-management features, mobile applications, mandatory cloud accounts, or cloud-only processing. An optional hosted service with accounts is planned; the desktop app and a self-hosted library never need one.

## Web access

Settings → Web access lets a browser open the library while inkling runs on the computer that keeps it. It is off until the user turns it on, and it listens only on that computer (`127.0.0.1`). Turning it on gives a pairing link; opening the link signs that browser in, and Sign out browsers replaces the link and signs every browser out. To reach it from another device, the user turns on Reach from anywhere. That gives a link to the hosted app, app.getinkling.dev (nightly.getinkling.dev on the nightly channel). A browser signed in to an inkling account opens the link and connects straight to the computer, encrypted. Our signaling server only introduces the two, and the library never leaves the computer, which must stay on with inkling open. Turning it on also turns web access on, and turning web access off turns it off. Under Advanced, the user can name their own signaling server, which must use `wss://`. To skip ours altogether, they can serve web access through Tailscale Serve or an HTTPS reverse proxy.

A browser can do what the app does with the library, except what needs the computer itself: exporting or importing a library, auto-import, and changing web access. Search, reading text in images and embeddings still run on the computer.

A library can also run on its own, with no desktop app, for someone who wants it on a server they keep: `bun run serve -- --library-directory <dir>` (see `docs/operations/self-hosting.md`). Web access is always on there, and the pairing link prints in the terminal.
