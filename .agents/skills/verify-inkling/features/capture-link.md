# Capture a link

Quick Capture's Web Link tab accepts an http or https URL, or a bare domain that is normalized to https. It rejects whitespace, missing hosts, dangerous schemes, and malformed hosts. Every link first appears immediately as an article-like card. The background extraction job can recard it as Video, Post, or Book from its final page or metadata, and a linked image or PDF becomes that file kind after the file arrives.

Saving the same page again opens the existing page card instead of duplicating it. URL comparison is canonicalized, so equivalent addresses, including tracking-parameter variants, can match. An active existing card is preferred; an archived one is restored. If Capture was opened inside a regular Pile, the existing card is also filed there before it opens.

## User path

- Press Ctrl/Cmd+L or open Capture and choose Web Link.
- URL: `capture-url-input`. Optional custom title: `capture-url-title`. Save: `capture-submit-btn`.

## Prove it live

Use fixture `empty`.

1. Press Ctrl/Cmd+L; inspect `Capture(Url)`.
2. Try `javascript:alert(1)` and inspect the validation error with the modal still open.
3. Enter `example.org/research` and a custom title. Save. Inspect one active article-like card, host label `example.org`, SQLite count 1, and toast `Saved web link to library.`
4. Open Capture again and save `https://example.org/research`. Inspect that active count remains 1, the modal closes, the existing item opens, and toast says it was already saved.
5. Repeat once with a tracking-parameter variant such as `https://example.org/research?utm_source=qa` when changing canonicalization.
6. Snapshot and audit the resulting detail or grid state.

When testing active-Pile capture, perform the first save inside a regular Pile and verify membership there and in Everything. For duplicate reopening inside a Pile, verify the existing card is added to that Pile without making a second row.

## Automated coverage

- `cargo test -p inkling-qa --test paste`: repeated paste of an equivalent page URL opens the existing card without duplicating it.
- `cargo test -p inkling-jobs a_saved_link_gets_the_card_for_what_it_is`: final YouTube, Mastodon, Goodreads, ordinary article, and book-metadata pages receive the right card kind.
- `inkling-qa run`: `pile_capture_and_url_hardening` covers hostile input rejection, direct link capture in a Pile, and duplicate skipping during pasted import. It does not prove that a repeated Capture-tab save opens the existing card.
- `inkling-qa run`: `capture_validation_and_sqlite_persistence` covers pasted import write-through and SQLite state.
- `cargo test -p inkling-app-state` covers `validate_http_url` and paste-link classification unit tests.

## Left out

The quick card appears before extraction. The QA fixture does not run the background fetch/embed job worker, so fetched article bodies, thumbnails, final URLs, and link-kind recarding belong to backend or integration coverage, not this live recipe.
