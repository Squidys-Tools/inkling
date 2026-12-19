# inkling visual direction

## Direction

A clean, warm workspace, dark or light, where the library grid gets the attention. The ink-blot
mascot adds personality from a fixed spot and never covers content.

## Composition

- A left sidebar holds navigation and Spaces, with the mascot and the inkling wordmark in its header.
- Search sits at the top of the library. While it has focus, the mascot leaves the sidebar and its eyes appear in the search field.
- The library grid is the center of attention. Notes, quotes, images, articles, documents and videos each have their own card treatment.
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
- In light, every card has a fine edge, since the ground is as pale as the cards, and glass and the item stage's picture lift with a softer, closer shadow. High contrast reaches into the cards: their small text, quotes, post details and Space marks get the same AAA text and 3:1 edges.
- Spaces pick one of six colors: the accent orange, green, blue, pink, purple and yellow. Light deepens each so a cover's outline still reads. The color draws the Space's kind on its cover: a dashed outline around a Regular Space's newest picture, and a seam splitting a Smart Space's two latest matches corner to corner.
- Body text uses the system UI stack, display text DM Sans, sizes and counts DM Mono, and quotes and note headings Libre Baskerville. Note text is Source Serif 4, and the reader offers font sets of its own.
- Floating controls over the library are glass, the one `Glass` component in `packages/ui`; cards never are. [tech-stack.md](tech-stack.md#styling) gives the limit on glass and why.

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
