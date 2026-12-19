# inkling visual direction

## Direction

A clean, dark workspace where the library grid gets the attention. The ink-blot
mascot adds personality from a fixed spot and never covers content.

## Composition

- A left sidebar holds navigation and Spaces, with the mascot and the inkling wordmark in its header.
- Search sits at the top of the library. While it has focus, the mascot leaves the sidebar and its eyes appear in the search field.
- The library grid is the center of attention. Notes, quotes, images, articles, documents and videos each have their own card treatment.
- The grid's columns follow the window. The user picks a card size, not a column count, so a wide screen shows more cards rather than bigger ones and a small window keeps them readable.
- The header stays compact: no hero statements or dashboard metrics.
- An open item replaces the library frame: its media sits on a dotted stage, with an inspector on the right.

## Materials and tokens

Tokens live in `packages/ui/src/tokens.stylex.ts`, the only file with color values. Use them through `stylex.create` and `stylex.props` rather than raw values.

- The ground and surfaces are dark and warm, and text is a warm off-white ink.
- The copper accent marks focus rings, selection and the primary action. Green marks processing that is going well.
- Notes and quotes sit on the dark surface, notes in the same ink as other text and quotes in a warm yellow.
- Spaces pick one of six colors: the accent orange, green, blue, pink, purple and yellow. The color draws the Space's kind on its cover: a dashed outline around a Regular Space's newest picture, and a seam splitting a Smart Space's two latest matches corner to corner.
- Body text uses the system UI stack, display text DM Sans, sizes and counts DM Mono, and quotes and note headings Libre Baskerville. Note text is Source Serif 4, and the reader offers font sets of its own.
- Floating controls over the library are glass, the one `Glass` component in `packages/ui`; cards never are. [tech-stack.md](tech-stack.md#styling) gives the limit on glass and why.

## Cards

Every card shares one anatomy: the content or its artwork first, then one quiet meta line of kind glyph, source and date, in small muted body type at the card's foot. The line sits in the same place on every kind, so the eye learns where to look and the artwork can differ freely.

- Cards of words, such as articles, notes, quotes, posts, PDFs and files, show the meta line at rest on the card's surface.
- Pictures, videos and books keep the whole card. Their meta line shows over a soft scrim at the foot only while the card is hovered or focused, and an image is never cropped to make room for it.
- Each kind keeps its own artwork, drawn in inkling's surfaces, ink and type. A post is drawn as a post, with its author, handle, words and media, but never in another product's colors, badges or logo; its source is the meta line's, like any other card's. Links in a card's words take the accent.
- An article leads with its picture when it has one, then its title and two lines of its summary. Read sits at the end of the meta line, and only when the article's text was saved.
- A video's duration sits at the top left, clear of the meta line it shows on hover.
- The add tile is a short dashed field at rest. It opens to a writing space only while it is in use, so it never takes the grid's attention from the cards.

## Mascot

- It lives in the sidebar header, beside the wordmark.
- At rest it drifts slowly; under reduced motion it sways gently instead.
- While background jobs run, it shows a notification dot.
- With search focused it looks attentive, and curious while the user types.
- When a capture fails, it looks sad.
- It is never the only sign of a state.

## Interaction grammar

- Search is the primary action and stays visible.
- Motion communicates something and never draws attention to itself.
- Durations and easings come from the `motion` tokens, whose durations drop to zero under reduced motion.
