# inkling visual direction

## Direction

A clean, warm workspace, dark or light, where the library grid gets the attention. The ink-blot
mascot adds personality from a fixed spot and never covers content.

## Composition

- A left sidebar holds navigation, Piles and Trails, with the mascot and the inkling wordmark in its header.
- Search sits at the top of the library. While it has focus, the mascot leaves the sidebar and its eyes appear in the search field.
- The library grid is the center of attention. Notes, quotes, images, articles, documents and videos each have their own card treatment.
- The grid's columns follow the window. The user picks a card size, not a column count, so a wide screen shows more cards rather than bigger ones and a small window keeps them readable.
- The header stays compact: no hero statements or dashboard metrics.
- An open item replaces the library frame: its media sits on a dotted stage, with an inspector on the right.

## Materials and tokens

Tokens live in `packages/ui/src/tokens.stylex.ts`, whose values are the dark palette. `packages/ui/src/themes.ts` overrides them for light and for high contrast, and the two are the app's only files with color values; the marketing site keeps its own palettes in `apps/site/src/tokens.stylex.ts`. Use tokens through `stylex.create` and `stylex.props` rather than raw values, and never branch on the theme in a component: a role that looks wrong in one theme gets a better value there.

- Three palettes share one hue. Dark has a warm near-black ground and a warm off-white ink. Light has a warm off-white ground, paper-white surfaces and a near-black ink, and its copper darkens until it passes WCAG AA as text on every surface. High contrast keeps either palette's surfaces and pushes text to AAA and edges and focus rings past 3:1. `themes.test.ts` checks those ratios.
- The theme is a class on `<html>` (light) and on `<body>` (high contrast). Switching it is one style recalculation and one repaint; nothing animates.
- Surfaces rise toward the reader in both palettes: the window is the deepest ground, and each raised surface is lighter than the one under it. Glass in light is a pale frost with a dark rim instead of a dark tint with a light one.
- The copper accent marks focus rings, selection and the primary action. Green marks processing that is going well.
- Notes and quotes sit on the surface, notes in the same ink as other text and quotes in a warm yellow, a deep ochre in light.
- An article keeps its own light paper in both themes, and a book its cloth. A post follows X's own theme, dark or light, and so does X's frame in the item view. A card with no picture draws a sheet in the theme's paper.
- In light, every card has a fine edge, since the ground is as pale as the cards, and glass and the item stage's picture lift with a softer, closer shadow. High contrast reaches into the cards: their small text, quotes, post details and Pile and Trail marks get the same AAA text and 3:1 edges.
- Piles and Trails pick one of six colors: the accent orange, green, blue, pink, purple and yellow. Light deepens each so a cover's outline still reads. The color draws the kind on its cover: a dashed outline around a Pile's newest picture, and a seam splitting a Trail's two latest matches corner to corner.
- Body text uses the system UI stack, display text DM Sans, sizes and counts DM Mono, and quotes and note headings Libre Baskerville. Note text is Source Serif 4, and the reader offers font sets of its own.
- Floating controls over the library, such as the search bar and the selection bar, are glass, the one `Glass` component in `packages/ui`; cards never are. [tech-stack.md](tech-stack.md#styling) gives the limit on glass and why.

## Cards

Every card shares one anatomy: the content or its artwork first, then one quiet meta line of kind glyph, source and date, in small muted body type at the card's foot. A source that says nothing, such as a file's type or a folder like Downloads, gives way to the kind's name. The line sits in the same place on every kind, so the eye learns where to look and the artwork can differ freely.

- Cards of words, such as articles, notes, quotes, posts, PDFs and files, sit on one surface a step above the grid inside a faint rim, with the meta line at their foot. There is never a card inside a card: a note's words sit on the card itself, not on a sheet within it.
- Pictures, videos and books keep the whole card, with no rim. Their meta line shows over a strong shade at the foot only while the card is hovered or focused, and an image is never cropped to make room for it.
- A card says each thing once. The meta line names the kind, so a card of words does not repeat it; a note's word count or a PDF's pages sit quietly above its title instead.
- Each kind keeps its own artwork, drawn in inkling's surfaces, ink and type. A post is drawn as a post, with its author, handle, date, words and media, but never in another product's colors, badges or logo; its meta line says Saved before its date, so the two dates never read alike. Links in a card's words take the accent. A note's words are set in the note editor's serif.
- An article leads with its picture when it has one, then its title and two lines of its summary. Its reading time follows the source, and Read ends the line when the article's text was saved. On a narrow card the date goes first, then the reading time, so the source stays readable.
- A video with no poster draws its own dark media surface with a centered play glyph and its length, then its title, so it never looks like a note. A video's duration sits at the top left, clear of the meta line.
- No card is laid out narrower than about 216px while a wider one fits, so card words never drop below 12px and the meta line never below 11px.
- The add tile is a short dashed field at rest. It keeps its size when it is clicked, and grows over the cards below only for a longer note while it is written, so the cards never move for it.

## Mascot

- It lives in the sidebar header, beside the wordmark. It is a light blot on the dark window and its portrait's dark blot on the light one; its shape and movement are the same in both.
- At rest it drifts slowly; under reduced motion it sways gently instead.
- While background jobs run, it shows a notification dot.
- With search focused it looks attentive, and curious while the user types.
- When a capture fails, it looks sad.
- It is never the only sign of a state.

## Interaction grammar

- Search is the primary action and stays visible.
- Motion communicates something and never draws attention to itself.
- Durations and easings come from the `motion` tokens, whose durations drop to zero under reduced motion.
- Movement from the keyboard does not animate: arrowing through the grid scrolls at once, stepping between items swaps them in place, and the quick preview only fades.

## Checks

Lint holds the rules above, so a review need not catch them. Each rule lives in `tools/oxlint-plugin/rules/`.

- `inkling/no-color-literals` rejects a color value outside the token file, and a named color such as `white` in a StyleX style.
- `inkling/type-scale` rejects a font size in pixels in the renderer's and `packages/ui`'s styles; use the `text` scale. Sizes from before the rule are counted per file in `tools/oxlint-plugin/type-scale-baseline.ts`, and a count may only go down.
- `inkling/one-glass` rejects a `backdropFilter` anywhere but `Glass` and the library's edge blur. How many glass surfaces a screen shows depends on what it composes, so review still counts those.
- `inkling/motion-budget` holds every `requestAnimationFrame`, `setInterval`, run on the `cardFx.ts` loop and endless animation in the renderer to its file's entry in `tools/oxlint-plugin/motion-budget.ts`. The entry names the AGENTS.md rule 2 allowance it repaints under or says what ends it, so a new one needs a maintainer to agree. An endless CSS animation also sets `animationName` to `none` under reduced motion.

A genuine exception to the first three takes `// oxlint-disable-next-line <rule> -- <reason>` on the line above it.
