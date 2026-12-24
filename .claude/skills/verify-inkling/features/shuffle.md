# Shuffle

Shuffle is a calm, user-started rediscovery session: up to 20 random untrashed items (`SHUFFLE_SIZE` in `shuffle/session.ts`), one at a time on `/shuffle`, each with ways to file, trash, open or step past it, ending on a closing card. The sidebar's **Shuffle** link sits between **Everything** and the Spaces and starts a new session every time it is clicked; a Space row's menu opens a shuffle of just that Space at `/shuffle?space=<id>`. Status: **driven** on 2026-12-23 on Windows 11 (library shuffle, next/previous, open and resume, trash then restore, the Space menu's shuffle, the closing card and Done back to the library). Redriven end to end on 2026-12-24 on the Linux instabox: sidebar Shuffle and Ctrl+Shift+S, resume, closing-card return, and Space-scoped shuffle returning to its Space after entering the Space first.

## Sub-features

- `shuffle-step` Next (→ or K) steps forward, Previous (←) steps back; the header reads `<n> of <count>`.
- `shuffle-act` the footer acts on the current item: **Move to Trash** (`shuffle-archive`, A or Backspace — trashes at once and steps forward, with Undo in the toast), **Add to Space** (`shuffle-space`, S — a flat menu of the Regular Spaces, only while one exists), **Open** (`shuffle-open`, Enter — opens `/item/<id>`).
- `shuffle-resume` opening an item and coming back (`back`) resumes the same session where it was, because the session is module state; the sidebar's Shuffle link instead starts a new one.
- `shuffle-restore` stepping back onto an item trashed in this run swaps Move to Trash for **Restore** (`shuffle-restore`), which brings it back.
- `shuffle-closing` after the last card a closing card reads `That’s <n>.` with **Shuffle again** (`shuffle-again`, a fresh sample) and **Back to library** (`shuffle-done`, esc). With nothing to shuffle it reads `Nothing to shuffle yet.` — or `Nothing in this Space to shuffle yet.` — and offers only the way back.
- `shuffle-space-scoped` a Space row menu's **Shuffle this Space** shuffles only that Space's items; the header names the Space beside the title and Done returns to the Space.

## How to get to it (user POV)

- Choose **Shuffle** in the sidebar, or press **Ctrl+Shift+S** (see [shortcuts](./shortcuts.md)); inside a Space, open the row's menu and choose **Shuffle this Space**. Step with →/K and ←, act with the footer buttons or their keys, leave with Esc or **Done**.

## Driving it through the app

Preconditions: seeded library, on `/`. Every action below is a `$I command`; `state.route` is `/shuffle` throughout, `/shuffle?space=<id>` when scoped.

- **Start.** `$I command shuffle` → route `/shuffle`. The focus is a `div` named with the item's text; `state.controls` lists `shuffle-done`, `shuffle-archive`, `shuffle-space`, `shuffle-open`, `shuffle-previous` (disabled on the first card) and `shuffle-next`. The sample is random: read the current item's id from `state`, never assume a title. `$I snap <name>`.
- **Step.** `click control=shuffle-next` advances (`<n> of <count>` moves up); `click control=shuffle-previous` returns to the same item — the footer title is the proof, since the sample does not reshuffle within a session. Notes and pictureless articles read as a centered page of their own words in the writing font instead of a card on the stage.
- **Open and resume.** `click control=shuffle-open` → route `/item/<id>`. `$I command back` → route `/shuffle` again, same item and position: the session resumes. `$I snap <name>`.
- **Trash and restore.** `click control=shuffle-archive` trashes the current item (toast `Moved to Trash` with its Undo) and steps forward at once; `db "SELECT archived FROM items WHERE id='<id>'"` reads `1`. `click control=shuffle-previous` steps back onto it: the control is now `shuffle-restore`, and clicking it restores the row (`archived` `0`).
- **Closing card.** Step forward past the last card (at most 20 in a full library, fewer in a small scope): the header's Done is gone and the card shows `That’s <n>.` with `shuffle-again` and a `shuffle-done` labeled `Back to library`. `click control=shuffle-done` → route `/`.
- **Space-scoped.** Enter the Space first (`command navigate to=/space/<id>`), as the user does. `command openMenu space=<id>` → the menu's first item is `shuffle` (`Shuffle this Space`); `command choose id=shuffle` → route `/shuffle?space=<id>`. In a one-item Space the single Next reaches the closing card at once. Done here returns to `/space/<id>` (Done is history-back first, so starting the menu from Everything returns there instead).
- **Keys.** The bindings are real keys: `press key=ArrowRight` or `press key=k` forward, `press key=ArrowLeft` back, `press key=s` opens the Space menu, `press key=a`/`press key=Backspace` trashes, `press key=Enter` opens (unless focus is on a button or link) and `press key=Escape` is Done. A context menu or dialog owns the keys while it is open. Driven with the controls on 2026-12-23; the key bindings are the same table [shortcuts](./shortcuts.md) proves.

## Gotchas

- The sample is random and the session is module state: two runs of the same recipe see different items, and a `navigate` away and back without the sidebar click resumes rather than restarting. Read every id from live `state`/`db`.
- `shuffle-space` renders only while at least one Regular Space exists; in a library with none it is simply absent.
- An item deleted or trashed from elsewhere while it is on screen is skipped forward automatically.
- While the overlay of [screenshot-capture](./screenshot-capture.md) or any dialog is up, shuffle keys are not answered — by design, since the dialog owns the keyboard.
