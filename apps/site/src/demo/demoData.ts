export type DemoKind = "image" | "note" | "quote" | "article" | "pdf";

export type DemoItem = {
  id: string;
  kind: DemoKind;
  title: string;
  description: string;
  body?: string;
  source?: string;
  image?: string;
  aspect?: number;
  note: string;
  tags: string[];
  piles: string[];
  archived?: boolean;
};

export type DemoCollection = {
  id: string;
  name: string;
  kind: "pile" | "trail";
  query?: string;
  kindFilter?: DemoKind;
};

export const INITIAL_COLLECTIONS: DemoCollection[] = [
  { id: "pile-design", name: "Design references", kind: "pile" },
  { id: "pile-japan", name: "Japan, spring 2027", kind: "pile" },
  { id: "trail-kyoto", name: "Kyoto", kind: "trail", query: "kyoto" },
  { id: "trail-reading", name: "Reading Room", kind: "trail", kindFilter: "article" },
  { id: "trail-quotes", name: "Quotes", kind: "trail", kindFilter: "quote" },
];

export const INITIAL_ITEMS: DemoItem[] = [
  {
    id: "great-wave",
    kind: "image",
    title: "The Great Wave off Kanagawa",
    description: "Hokusai’s woodblock print, about 1831. Fuji sits small under the curling wave.",
    source: "commons.wikimedia.org",
    image: "things/great-wave",
    aspect: 1.48,
    note: "Indigo and Prussian blue palette reference for print covers.",
    tags: ["japan", "wave", "ocean", "blue", "woodblock", "kyoto", "hokusai", "art"],
    piles: ["pile-design", "pile-japan"],
  },
  {
    id: "note-kyoto",
    kind: "note",
    title: "Kyoto, three days",
    description:
      "Day 1 — east side Kiyomizu-dera early, before the buses. Walk down Sannenzaka and Ninenzaka. Day 2 — Arashiyama bamboo grove at 7:30, Togetsukyō bridge, lunch by the river.",
    body: "Day 1 — east side Kiyomizu-dera early, before the buses. Walk down Sannenzaka and Ninenzaka. Gion in the evening.\n\nDay 2 — Arashiyama bamboo grove at 7:30, Togetsukyō bridge, lunch by the river.\n\nDay 3 — Philosopher’s Path and Nanzen-ji aqueduct before catching the evening Shinkansen.",
    source: "Quick note",
    note: "Book seats on the right side (E) for Mount Fuji views.",
    tags: ["kyoto", "japan", "trip", "itinerary", "temple", "bamboo"],
    piles: ["pile-japan"],
  },
  {
    id: "earthrise",
    kind: "image",
    title: "Earthrise, Apollo 8",
    description: "Blue Earth rising above the cratered lunar horizon, December 1968.",
    source: "nasa.gov",
    image: "things/earthrise",
    aspect: 1.0,
    note: "Found by searching “moon from orbit”.",
    tags: ["moon", "earth", "orbit", "nasa", "apollo", "blue", "photo"],
    piles: ["pile-design"],
  },
  {
    id: "quote-seneca",
    kind: "quote",
    title: "“It is not that we have a short time to live, but that we waste a lot of it.”",
    description: "Seneca — On the Shortness of Life",
    body: "It is not that we have a short time to live, but that we waste a lot of it. Life is long enough, and a sufficiently generous amount has been given to us for the highest achievements if it were all well invested.",
    source: "Seneca",
    note: "Good reminder when pruning scope.",
    tags: ["quote", "seneca", "time", "philosophy"],
    piles: ["pile-design"],
  },
  {
    id: "article-quiet",
    kind: "article",
    title: "Tools for Quiet Thought: Designing Software That Stays Out of the Way",
    description:
      "On warm surfaces, deliberate typography, and why personal libraries should feel like a well-lit studio table rather than a spreadsheet.",
    body: "Good reference tools feel like a quiet studio table. You set down a book, clip a paragraph, sketch a margin note, and return weeks later to find everything where your eye expects it.\n\nThree qualities of calm software:\n\n1. Immediate response — every keystroke, scroll, and search query lands on the very next frame.\n2. Warm legibility — ink and paper tones that remain restful across hours of reading.\n3. Local ownership — your library lives in a single inspectable SQLite file on your machine.",
    source: "example.org · 5 min read",
    note: "Core design thesis for calm local-first software.",
    tags: ["design", "software", "reading", "typography", "calm", "article"],
    piles: ["pile-design"],
  },
  {
    id: "kiyomizu",
    kind: "image",
    title: "Kiyomizu-dera wooden stage",
    description: "Cedar veranda overlooking maple hills in eastern Kyoto.",
    source: "commons.wikimedia.org",
    image: "things/kiyomizu",
    aspect: 1.33,
    note: "Arrive before 7am for quiet light.",
    tags: ["kyoto", "temple", "japan", "wood", "architecture", "autumn"],
    piles: ["pile-japan"],
  },
  {
    id: "pdf-resnet",
    kind: "pdf",
    title: "Deep Residual Learning for Image Recognition.pdf",
    description: "Skip connections that let very deep vision networks train cleanly. 12 pages · OCR indexed.",
    body: "We present a residual learning framework to ease the training of networks that are substantially deeper than those used previously. We explicitly reformulate the layers as learning residual functions with reference to the layer inputs.",
    source: "arxiv.org · 12 pages",
    note: "Section 3.2 has the bottleneck block diagram.",
    tags: ["pdf", "paper", "vision", "machine learning", "resnet"],
    piles: ["pile-design"],
  },
  {
    id: "arashiyama",
    kind: "image",
    title: "Arashiyama bamboo grove",
    description: "Tall green bamboo stalks lining the walking path in western Kyoto.",
    source: "commons.wikimedia.org",
    image: "things/arashiyama",
    aspect: 1.33,
    note: "Morning mist makes the green glow.",
    tags: ["kyoto", "bamboo", "green", "forest", "japan", "walk"],
    piles: ["pile-japan"],
  },
  {
    id: "quote-maeda",
    kind: "quote",
    title: "“Simplicity is about subtracting the obvious and adding the meaningful.”",
    description: "John Maeda — The Laws of Simplicity",
    body: "Simplicity is about subtracting the obvious and adding the meaningful.",
    source: "The Laws of Simplicity",
    note: "",
    tags: ["quote", "design", "simplicity", "maeda"],
    piles: ["pile-design"],
  },
  {
    id: "aurora-iss",
    kind: "image",
    title: "Aurora Australis from orbit",
    description: "Green atmospheric ribbon photographed from the ISS.",
    source: "nasa.gov",
    image: "things/aurora-iss",
    aspect: 1.45,
    note: "Color gradient reference for night transitions.",
    tags: ["aurora", "green", "night", "orbit", "nasa", "sky"],
    piles: ["pile-design"],
  },
  {
    id: "article-nightsky",
    kind: "article",
    title: "How to photograph the night sky with a phone",
    description: "A small tripod, a wall, or a bag of rice is all you need for crisp stars.",
    body: "Any exposure longer than a second needs support. A small tripod is best; a wall, a bag of rice, or a shoe will do. Use the self-timer so your finger does not shake the frame.\n\nGet away from streetlights and let your eyes adjust for twenty minutes. Turn off the flash, set the shutter to 10–30 seconds, and lock focus on a bright star.",
    source: "example.org · 3 min read",
    note: "Try on the next clear winter night.",
    tags: ["night", "stars", "photography", "sky", "guide", "article"],
    piles: [],
  },
  {
    id: "note-packing",
    kind: "note",
    title: "Packing list for Kyoto",
    description: "Passport, rail pass voucher, coin purse, comfortable walking shoes, compact umbrella, USB-C power adapter.",
    body: "Passport & Kansai rail pass voucher\nCoin purse (lots of ¥100 coins for lockers and temples)\nComfortable walking shoes that slip off easily\nSmall hand towel\nCompact umbrella\nPower adapter (Type A)",
    source: "Quick note",
    note: "Check weather 48h before flying.",
    tags: ["kyoto", "packing", "travel", "japan", "checklist"],
    piles: ["pile-japan"],
  },
];
