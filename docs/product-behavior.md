# Product behavior

## Product principles

- Capture must be faster than deciding where something belongs.
- Search is the primary organizing system.
- Every saved item should receive a visual treatment appropriate to its content.
- AI classification is invisible implementation detail.
- Do not provide confidence scores or AI-management workflows.
- There are no tags. A word worth finding goes in an item's title or note, and Piles and Trails are available for intentional projects, not required maintenance.
- Local processing is explained during onboarding and settings, not repeatedly in the main interface.
- User-authored notes and content must never be silently rewritten by AI.
- When AI processing fails, search falls back to metadata and text.
- Processing runs after capture, and the app stays usable while it is incomplete.
- The library should encourage rediscovery, not only storage.
- The interface calls what the user keeps their library, everywhere, and says what a setting gets them rather than how it works.

## Capture behavior

### URL capture

When a user pastes or saves a URL, the item and its card appear at once, titled with the domain unless the capture supplied a title. A video link shows as a video card from the start. A background job then fetches the page, extracts the article, sanitizes it, and stores its text, author, date, images and safe embeds; an X post link becomes a post card once that job has run. A post's avatar, photos, video and GIF posters, quoted post and link card pictures are downloaded into the library, and its card shows only those copies, so it still looks whole offline or after the post is deleted; a picture that could not be downloaded is left off the card rather than loaded from X. Any other saved page's card picture and up to 24 of its article's images (5 MB each, 40 MB in all) are downloaded the same way, so the card and the reader still show them offline or after the page is gone; a picture that could not be downloaded still loads from the page. The page's title replaces the domain unless the user renamed the card first, and a description the user wrote is kept.

If extraction fails, retain the URL, title, domain, and any metadata that was successfully found.

### Image capture

Images can be added by file picker, drag-and-drop into the main library grid view, clipboard, screenshot capture, or the Chrome extension.

Add → Screen in the desktop app first makes inkling's windows invisible, so they stay out of the shot, then freezes every display at its native resolution and covers each with a calm overlay: the frozen screen, dimmed, under a crosshair, with a small toolbar at the top. Dragging clears a region at full brightness, framed so it reads on light and dark screens, and its size in pixels follows the corner being dragged; releasing the button, or pressing Enter mid-drag, saves that region. A click, or a drag a few pixels across, saves nothing and leaves the overlay ready, and Enter without a region does nothing. Only Space or the toolbar's Whole screen button save the display under the pointer, and Escape or Cancel saves nothing. inkling then comes back in front, and the card appears at once in the Pile that was open, like any other image. Programs settle the overlay with the `screenshot-save` and `screenshot-cancel` controls, which the window's state lists while it is up. On macOS the first screenshot asks for screen recording; while it is refused, Add → Screen says where in System Settings to allow it instead of saving the wallpaper. The web app uses the browser's own screen picker and saves the whole screen or window it shares.

[extension/README.md](../extension/README.md) describes the Chrome extension's popup and right-click menu. The popup draws its preview with the library's own card components, and a title left blank there lets the app take the page's own. The app downloads a saved image itself; if that fails, it keeps the page instead.

Saves from the extension reach a running inkling. **Keep running in the tray** (Settings → Browser extension, off by default) lets them arrive after the user quits: the window and everything it holds in memory go, while saves are still taken in and processed, and inkling starts that way at sign-in. The tray icon opens inkling again or quits it altogether.

Background jobs read an image's text with OCR, measure its colors for the item view's palette and for search by color, and embed it for semantic and similar-image search. None of this is shown as AI output.

### Saving something again

Capturing a page the library already has, the same file, or a near-identical image (a re-encoded or resized copy, not an edited or recolored one) saves nothing new: the existing item opens, untouched, and a Pile the capture was aimed at gains it. Pages match on the URL without its scheme, default port, trailing slash, fragment, parameter order or tracking parameters. A match in the Trash counts too: capturing it again restores it from the Trash and opens it. Notes and quotes never match. Files and images saved before this behavior existed are matched only by their URL, never by their contents.

### Importing from another app

Settings → Library → Import from another app reads links saved elsewhere: bookmarks exported from any browser (Netscape bookmark HTML, which Raindrop and Pinboard also write), Pocket's CSV export and its older HTML one, Raindrop and Instapaper CSV, any CSV with a `url` column, and a text file with one link per line. Dropping a browser, Pocket, Raindrop or Instapaper export onto the library imports it too; any other dropped file, a plain list of links included, is saved as a file. Only http and https links are read, never `javascript:` or other schemes, and a link filed twice in the export is one link.

Before anything is saved, a summary says how many links the file holds and how many are already in the library ("412 links from Pocket, 3 already in your library"), that tags, folders and notes come along and stay searchable, that no Piles or Trails are created, and that cards already in the library stay as they are. On Import every new link becomes a link card at once, at the top of the library, and pages the library already has are skipped as in [Saving something again](#saving-something-again), though an archived one stays archived. A card keeps the title it had in the other app, which the page's own title never replaces, and is dated when it was saved there. Its tags, its folder and any note or highlights the export carries are kept with the item and search matches them: the item view's Details show Imported from, the Folder as a path ("Reading › Design"), and the Tags as chips that each run a search for that tag; the note appears as an Imported note, apart from anything the user writes in inkling. They make no Piles or Trails. Each page is then read by the same background job as a saved URL, through the job lanes every capture shares, so an import queues its pages instead of fetching them all at once; a card stays a title and domain until its page is read, and keeps them if the page cannot be read. Reading a page never moves its card.

The notice after an import offers Undo, and Settings → Library keeps a Last import row (where from, when, how many links) with Undo import until it is used or nothing is left to undo. Undo asks first, then removes the import's links except those the user has renamed, moved to the Trash or added to a Pile since, which stay as ordinary items. The `importLinks`, `lastLinkImport` and `undoLinkImport` calls do the same for a program.

### Notes and quotes

A quick note opens at once and stays lightweight. Opening a saved note opens its item view like any other card; Edit note there opens its text as a page, edited in place and written only on Save.

A quote keeps its source URL when it has one and shows as a quote card.

Every item that is not a note has a note of its own under its title in the item view: the user's words about it, such as why it was saved or what to find it by. It saves as the user types, after a short pause, when the field loses focus and when the item closes, with no Save button; Escape leaves the field and a second Escape closes the item. The note is stored exactly as typed and apart from anything extraction found, which never writes to it. Search finds an item by its note's words, and its meaning joins the item's embedding.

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

Every card ends on the same meta line: its kind's glyph, where the item came from and when it was saved. Where it came from is a web link's site, else a label such as Screenshots; a local path, a file's MIME type and a catch-all folder such as Downloads, Desktop, Documents or Pictures are never shown, and a card with none of these names its kind. A post's line reads "Saved" before its date, since the post shows the date it was posted. Cards of words (articles, notes, quotes, posts, PDFs and files) show the line under their words on the card's own surface. Images, videos and books fill their card, and show the line over its foot only while the card is hovered or focused. An article card shows its lead picture when it has one, its title, two lines of its summary, its reading time after the source, and a Read button when its text was saved; on a narrow card the date is left out first, then the reading time. A video with no poster shows a play glyph, its length when known, and its title.

The grid's column count follows the window. Settings > Appearance > Card size picks Small, Medium or Large, the width each card aims at, and a row holds as many as fit; Medium fits four beside the sidebar in a 1440-wide window. No card is laid out narrower than 216px while a wider one fits. Larger cards (Ctrl or Cmd with = or +), Smaller cards (with -) and Default card size (with 0) step the size, as does Ctrl with the wheel or a trackpad pinch, while the grid is showing. A fixed column count chosen in an earlier version becomes the size nearest it.

Everything opens with the add tile in its first cell: a short field for typing a note or pasting a link. Clicking into it moves nothing; a longer note grows it over the cards below while it is written.

The grid is one stop for Tab. Inside it the arrow keys move between cards by where they sit: Up and Down within a column, Left and Right to the card beside the current one in the next column, Home and End to the first and last card. A card the keys reach scrolls into view at once, without animation. Enter opens the focused card. Space opens a quick preview over the grid with the card's picture large, its title and its source; Left and Right step to the previous and next item in the grid's order, Enter or Open opens the item, and Space or Escape closes the preview with the last item's card focused.

Ctrl-click (Cmd-click on macOS) picks a card without opening it, and again puts it back. Shift-click picks every card from the last one picked to the one clicked, in the grid's order; Shift with an arrow key, Home or End does the same from the focused card. Ctrl+A (Cmd+A) picks every card in the view, reading the rest of Everything, a Pile, a Trail or the Trash first, and Escape clears the selection. A plain click still opens the item. Hovering or focusing a card shows an empty circle straddling its top-left corner, and clicking the circle picks or unpicks the card without a modifier; a picked card has a copper ring and keeps the circle, filled with a check. A new scope or search starts with nothing picked, and a card that leaves the view leaves the selection.

While cards are picked, a glass bar at the bottom of the grid says how many and acts on all of them at once: Add to Pile opens a menu of the Piles, Remove from Pile appears inside a Pile, Move to Trash (Restore in the Trash) applies at once, and Copy links copies each web link on its own line. Archive, Add to Pile and Remove from Pile each answer with one notice whose Undo reverses exactly the items it changed, leaving alone any that were already archived or already filed. Copy links names how many it copies when only some of the picked items have a link, and is unavailable when none do. Dragging a picked card carries the whole selection, and any other card carries itself; the cards in flight fade, and in a browser the pointer carries a small tile with the grabbed card's thumbnail and how many items it carries; on the desktop it carries the dragged card's file icon. Dropping on a Pile in the sidebar, which lights up under the drag, files them there. On the desktop the same drag still leaves the window as the dragged card's file, and a card dropped back on the window is never saved again.

## Search

Search takes plain words, with no operators or filters; quotes and symbols are never operators. Text matches keep up with typing: once the field holds two letters, each keystroke asks for the first screenful of text matches, and they replace the last results as soon as they arrive. Until then, and while a keystroke finds nothing, the last results stay on screen, and cards that still match are kept, not drawn again. A slower, older answer never replaces a newer one. The full search runs after a pause in typing or on Enter: every text match, then matches by meaning. Only that full search reads embeddings, and a color query waits for it. The last word may be unfinished, so it also matches the start of a longer word ("hund" finds "hundred") once it has two letters. Text matches cover titles, descriptions, note and article text, OCR text, domains, and metadata such as authors. Titles that hold the words in the order typed come first, then every other text match, newest first. Matches by meaning, over text and image embeddings, join them when the query's embedding is ready, so a query finds items that never use its words. They are added after the text matches, with no label, and never move a result already on screen. If the models are unavailable, text search still answers. English color words (red, light blue, navy, black and white) rerank the results: images and screenshots whose measured pixels show those colors, and cards whose own words name them, move above the rest, which stay below in order. The remaining words are searched as text, so "red car" finds cars and lists the red ones first. A query of only colors also brings in the images that show those colors most. Matches by meaning that arrive later still join below, whatever their colors. Concepts drawn from images and articles, and colors in Trails, are planned.

A search that finds nothing says so with the query in its headline, suggests fewer or different words, and offers Clear search, which puts the cursor back in the search field; the empty library has its own message. A search that fails says "Search didn’t finish" with Try again, and the reason goes only to the developer console.

The item view's Similar section shows images that look like an image, or articles, notes and quotes close in meaning to a text item.

Typing `>` as the first character turns the search field into a list of commands, marked by a `>` at the start of the field. The list groups the commands the keyboard shortcuts run, a Go to row for Everything, the Trash and each Pile and Trail, and a row for each Settings section, and shows each place by its own name and the mark the sidebar or Settings gives it. Only commands that do something there are listed: Back appears only with somewhere to go back to. Letters typed after the `>` narrow the list, best match first, matching a row's name or its full phrase ("go to space recipes", "open settings library"); once any row matches as a run of letters, rows that only hold the letters scattered drop out. Each command shows its shortcut. ↑ and ↓ move, Enter runs the row as its shortcut would, and Escape or Backspace before the first letter brings back the search that was in the field; with no search there, Escape closes the field. Matching runs over that fixed list, never a search of the library. Going to a place clears the search, as the sidebar does. The empty field's hint and the shortcuts dialog each mention `>` once.

## Piles and Trails

Piles and Trails are the collections in the sidebar (the code and the database call both a Space). A Pile holds what the user puts in it; a Trail follows a saved search. Users can create, rename, reorder, recolor and delete them, and deleting one never deletes its items. Whether one is a Trail or a Pile is chosen when it is created and does not change afterwards. The sidebar shows Piles and Trails as two groups, Piles first, each with its own heading and +. The + beside Piles starts a Pile and the + beside Trails starts a Trail, which asks for the search to follow; the form can still switch between the two. Moving a Pile or Trail up or down, by its menu or by dragging, keeps it within its group. Each one's menu picks its color from the six swatches, the current one marked.

Every surface uses one verb pair for filing: Add to Pile and Remove from Pile, with each menu item naming its Pile.

### Trails

A Trail saves the search that was in the field when Save as Trail was chosen, and runs it each time it loads, matching items the way search does. The new-Pile-or-Trail form shows that search and keeps it if the user switches the form to Pile and back; while it is a Pile, the form says the search will not be saved. Its stored query can also hold an item kind, which no control in the app sets yet. Removing an item from a Trail excludes it there; the item's right-click menu then offers to add it back.

A Trail shows its search in one line under the search bar. Clicking it edits the search in place: Enter or clicking away saves it and the Trail runs again, and Escape cancels. Saving an empty field keeps the saved search, since an empty Trail would only repeat Everything; to start over, delete the Trail. Editing keeps the stored item kind. A Trail with no search text of its own says plainly what it matches instead (pictures of what its name names, every item of its kind, or everything), beside Add a search.

A Trail with no item kind filter whose search text names only photo subjects, or with no filters at all whose name does ("Cats", "Photos of dogs and horses"), shows images of those subjects instead of everything. The subjects are cat, dog, bird, horse, car, bicycle, flower, tree, mountain and beach, in English, with their plurals and a few synonyms (kitten, puppy, bike, pony). Each analyzed image is labelled by the nearest of these, a screenshot, or about ninety other common subjects, so a lion or a screenshot of a chat about cats stays out; close look-alikes such as a truck for a car can still get in. An image that is not analyzed yet, or every image while the search model cannot answer (not downloaded yet, or the worker busy), counts when its title, description or OCR text name a subject; the preview, which has no image model, always works this way. Any other name leaves an unfiltered Trail listing everything. Renaming never changes the saved query; only editing the search does.

### Piles

Piles hold items the user adds by hand, from the item view's Add to Pile button, a card's right-click menu, the selection bar's Add to Pile, or by dragging cards onto the Pile in the sidebar. The item view lists the Piles an item is in.

Moving an item to the Trash hides it from a Pile without removing it, so restoring the item returns it to the Pile it was filed in. Deleting an item for good removes it from every Pile and Trail.

## Shuffle

Shuffle is how the library brings back what the user saved and forgot. The user starts it from Shuffle in the sidebar, Ctrl+Shift+S (⌘⇧S on macOS), or Shuffle this Pile (or Trail) in a Pile's or Trail's menu; nothing ever starts it for them. It draws up to 20 unarchived items at random, each once, from the library or the Pile (a Trail draws from the matches it shows), and shows them one at a time on the dotted stage with the title, kind, source and date, and its place in the run ("3 of 20"). Pictures show at fit, with no zoom controls. A note, or an article with no picture, shows its own words on a page instead of a card.

- Next (→ or K) moves on; Previous (←) steps back within the run.
- Add to Pile (S) opens the Piles to file the item in, or take it out of.
- Move to Trash (A or Backspace) moves the item to the Trash and moves on; the toast's Undo restores it, and so does Restore when Previous comes back to it.
- Open (Enter) opens the item view; closing it returns to the same place in the run.
- Done (Escape) goes back to where Shuffle started.

The run ends on a closing card ("That’s 20.") with Back to library and Shuffle again. Items change with a short fade, none under reduced motion. Selection is random, not AI, and Shuffle has no notifications, streaks or counts of unseen items.

## Item view

Opening a card grows it into the library frame, and the item view replaces the library until it closes. The library stays where it was underneath, so closing flies the item back into its card.

- The item's media sits on a dotted stage. Images zoom and pan, and show their pixels when zoomed far in.
- A note, an article with no picture, or a file with a description has its own words on the stage instead: a page of them in the writing face, as wide as they need, that scrolls by wheel or keyboard and fades only where more follows. A note keeps its headings, lists, to-dos and their done state, quotes and code, without the Markdown markers or a second copy of the title; an article's page is labelled with its site. A very long text stops after its first pages and ends with a way to the rest: the note's page or the reader. The stored text is unchanged. An item with neither a picture nor words shows its card's sheet, standing whole on the stage.
- An inspector on the right holds the title, the user's note, Piles and details. It is one page: Info fills the first screen and Similar follows below it, reached by scrolling or from the Info and Similar buttons above. An image's color palette stays pinned while the page scrolls.
- An action bar files the item in a Pile, opens the original, shows a file in its folder, and moves it to the Trash. An item in the Trash can be restored or deleted for good.
- The view closes only from Close or Escape, which focuses the item's card in the grid and scrolls it into view. Mouse side buttons and Alt+Left/Right step back and forward through opened items.
- Left and Right, outside a text field and with no PDF open, step to the previous and next item of the grid underneath (Everything, a Pile, a Trail or search results) in its order. A step replaces the open item instead of adding to history, so Close and Back still return to the grid in one step.

## Trash

Move to Trash, from a card's right-click menu or the item view, takes an item out of the library at once. There is no confirm: the toast's Undo brings it back. Delete or Backspace does the same on a focused card or an open item, and on macOS so do ⌘⌫ and ⌫; in a text field these keys still edit the text.

The Trash, at the bottom of the sidebar, shows each item faded, with when it was moved there, Restore, and Delete permanently. Empty Trash… deletes every item in it. These two are the only ways an item is deleted, and both ask first, because they cannot be undone. Nothing leaves the Trash on its own: items stay until the user restores them or empties it. Search, Piles and Trails leave items in the Trash out.

The Trash's route is `/trash`. `/archive`, from when it was called the Archive, leads there.

## Reading and writing

Articles open in a distraction-free reader with clean typography, images, headings and links, code blocks, footnotes where available, safe supported video embeds, and an original source link at the bottom.

A note's page is a sparse writing view with headings, bold text, links and interactive todos, in a WYSIWYG Markdown editor.

## Onboarding

The desktop app's first launch opens one welcome screen inside the app frame, and Settings → General can show it again. It names the three ways to save (paste, drop, and Add), says that the library is a folder on this computer, giving its path, with no account and nothing uploaded, and offers two ways on: Start empty, or Add a few samples. Paste and drop work on the welcome itself and lead into the library. Once the welcome has shown, later launches open on the library however the user left it.

The samples are eight items that ship with the app: four public-domain pictures, a screenshot, a short PDF essay, a note and a quote. They are saved through the same capture calls as anything else, so their cards appear at once and they are read and indexed in the background, with no network. Each is marked as a sample when it is created, and a capture that answers an item the user already has never marks it. While any sample is left, a quiet banner above Everything gives the search shortcut and a search that finds one, and offers Remove samples, which deletes every item still marked, archived ones too. A sample the user saves again or writes in (a new title, description or note) is theirs from then on, so Remove samples keeps it.

An empty Everything has its own empty state, distinct from a search with no results: it repeats the three ways to save and offers the samples again.

## Diagnostics

In the desktop app, Settings → General copies the end of the log as a report and opens the folder that holds the log. The log holds what the app did and what went wrong, never what the user saved, searched for or named, so they can send it to someone. inkling itself never sends it.

## Triage

`inkling triage` finds out what is wrong with someone's inkling using their own coding agent (Claude Code, Codex or Antigravity) on their own account. It runs with `npx inkling-app@latest triage` on any computer with Node.js, even when inkling is damaged or did not install, and it also ships in the app, where it works when inkling does not open. It writes a folder outside the library with a guide, copies of the logs, and a check of the library in counts: schema, SQLite's own check, items by kind and failed jobs. Then it says what the agent will read and where that goes, asks before it starts, and hands over the terminal.

It is a command for developers and other people used to a terminal, so no screen, message or button in the app offers it. In the app, on Windows it is `resources\bin\inkling.cmd` in the installed app's folder, and `inkling path add` makes plain `inkling` work in any new terminal; macOS and Linux run the app's own binary with `triage`.

The guide tells the agent never to open the library, to ask before it changes anything, and to offer what fits: getting inkling working again on that computer, or an issue. It does not offer changes to inkling's code. An issue is public, so the agent shows its whole text and waits for a yes. inkling itself sends nothing. With no agent installed, the command says how to use the folder with any other.

## Appearance

inkling comes in light and dark, and starts in dark. Settings → Appearance → Theme can hold it to Light instead, or to System, which follows the computer's setting and changes as it changes. Contrast follows the computer's request for more contrast, or can be held to Standard or High. High darkens text, edges and focus rings on light and brightens them on dark, without changing the surfaces. In the desktop app the title bar and the system's own dialogs and menus follow the theme, and the window opens in the last theme without a flash. An article keeps its light paper in either theme, and a post follows X's own dark or light look, as does the post X shows in the item view.

## Settings

Settings → General leads with the library itself: how many things it holds and, in the desktop app, the folder it lives in, with Show in folder. The browser preview says that nothing is saved there. Its Storage & backups link opens the section of that name, which exports a copy and restores one.

Settings few people need wait under an Advanced disclosure at the end of their panel: Window buttons in Appearance, the update channel in Updates, and the signaling server in Web access. Each Advanced summary has a control id, as every control in it does, so a program can open it and reach them.

## Explicit non-goals

The first releases should not include social feeds, likes, public profiles, collaboration, complex project-management features, mobile applications, mandatory cloud accounts, or cloud-only processing. An optional hosted service with accounts is planned; the desktop app and a self-hosted library never need one.

## Web access

Settings → Web access lets a browser open the library while inkling runs on the computer that keeps it. It is off until the user turns it on, and it listens only on that computer (`127.0.0.1`). Turning it on gives a sign-in link; opening the link signs that browser in, and Sign out browsers replaces the link and signs every browser out. To reach it from another device, the user turns on Access from other devices. That gives a link to the hosted app, app.getinkling.dev (nightly.getinkling.dev on the nightly channel). A browser signed in to an inkling account opens the link and connects straight to the computer, encrypted. Our signaling server only introduces the two, and the library never leaves the computer, which must stay on with inkling open. Turning it on also turns web access on, and turning web access off turns it off. Under Advanced, the user can name their own signaling server, which must use `wss://`. To skip ours altogether, they can serve web access through Tailscale Serve or an HTTPS reverse proxy.

A browser can do what the app does with the library, except what needs the computer itself: exporting or importing a library, auto-import, and changing web access. Search, reading text in images and embeddings still run on the computer.

A library can also run on its own, with no desktop app, for someone who wants it on a server they keep: `bun run serve -- --library-directory <dir>` (see `docs/operations/self-hosting.md`). Web access is always on there, and the pairing link prints in the terminal.

## AI tools

Settings → AI tools lets an AI app the user already uses, or a terminal, search their library. Reading and saving are separate switches, both off until the user turns them on, and the library itself enforces them. Nothing an AI tool can call edits or deletes, and the Trash is not shown to it.

The panel has one switch for each of Claude, Claude Code, ChatGPT and Codex, Antigravity, Grok Build, Cursor, VS Code and LM Studio, and under them the MCP config to copy for any other app. A switch is on when that app's settings name an `inkling` server. Turning it off asks first, then takes out only that entry. Turning it on adds inkling the way that app documents it: Cursor, VS Code and LM Studio get an install link the user confirms there; Claude Code is added with its own command, which is copied to the clipboard instead when inkling cannot run it; the rest get one entry in their settings file, leaving everything else in it as it was. A settings file that cannot be read is not changed. Connecting never turns on reading or saving.

The same things are commands and MCP tools: `inkling search`, `list`, `get`, `file`, `spaces` and `add`, and `inkling mcp`, which serves search_library, list_items, get_item, get_item_image, list_spaces and save_to_library over standard input and output. All six tools are always listed; one that is switched off answers with the setting to turn on. Only the command line saves files, since an AI app would have to name a path on the computer to do it.

A link saved this way has to name a public website, so a page an AI tool has read cannot make inkling fetch a device on the user's network. Answers are summaries and parts of long text, never article HTML or a path inside the library, and requests are limited per minute. The command starts inkling's background service when inkling is closed, and the service stops a few minutes after the last request, once what was saved has been processed.
