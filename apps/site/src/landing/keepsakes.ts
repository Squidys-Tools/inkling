// Only the sample card id travels with the visitor. Nothing is persisted or sent.
export const PRINTS = [
  { id: "wave", file: "great-wave", title: "The Great Wave", query: "a big blue wave" },
  { id: "earth", file: "earthrise", title: "Earthrise", query: "the moon from orbit" },
  { id: "wheat", file: "wheat-field", title: "Wheat Field", query: "yellow wheat field" },
  { id: "shower", file: "sudden-shower", title: "Sudden Shower", query: "rain on a bridge" },
  { id: "aurora", file: "aurora-iss", title: "Northern lights", query: "green lights" },
  { id: "arashi", file: "arashiyama", title: "Arashiyama", query: "cherry blossom" },
  { id: "saturn", file: "saturn-equinox", title: "Saturn at equinox", query: "saturn rings" },
  { id: "apollo", file: "apollo-11-launch", title: "Apollo 11", query: "rocket launch" },
  { id: "kiyo", file: "kiyomizu", title: "Kiyomizu-dera", query: "old temple" },
];
export type Print = (typeof PRINTS)[number];
