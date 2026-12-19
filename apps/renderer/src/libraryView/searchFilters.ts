import type { SearchKind } from "@inkling/contracts/item-kinds";
import type { Filter } from "@inkling/ingestion/search-query";
import * as stylex from "@stylexjs/stylex";
import { kindColor } from "@inkling/ui/tokens.stylex";

/** Every kind search can narrow to, as a chip names it, in the browse panel's order. */
export const kindLabels: Record<SearchKind, string> = {
  Image: "Images",
  Screenshot: "Screenshots",
  Article: "Articles",
  Note: "Notes",
  Quote: "Quotes",
  PDF: "PDFs",
  Video: "Videos",
  Post: "Posts",
  Book: "Books",
  File: "Files",
};

const months = [
  "January",
  "February",
  "March",
  "April",
  "May",
  "June",
  "July",
  "August",
  "September",
  "October",
  "November",
  "December",
];
const spanLabel = { week: "week", month: "month", year: "year" };

/** What a filter chip in the search field says. */
export function filterLabel(filter: Filter) {
  if (filter.field === "kind") return kindLabels[filter.kind];
  if (filter.field === "site") return filter.site;
  const { date } = filter;
  if ("span" in date) {
    if (date.span === "day") return date.back ? "Yesterday" : "Today";
    return `${date.back ? "Last" : "This"} ${spanLabel[date.span]}`;
  }
  if ("month" in date) return [months[date.month - 1], date.year].filter(Boolean).join(" ");
  return String(date.year);
}

// Each kind's dot in the hue the Settings breakdown paints it; a screenshot is an image.
export const kindDots = stylex.create({
  Image: { backgroundColor: kindColor.image },
  Screenshot: { backgroundColor: kindColor.image },
  Article: { backgroundColor: kindColor.article },
  Note: { backgroundColor: kindColor.note },
  Quote: { backgroundColor: kindColor.quote },
  PDF: { backgroundColor: kindColor.pdf },
  Video: { backgroundColor: kindColor.video },
  Post: { backgroundColor: kindColor.post },
  Book: { backgroundColor: kindColor.book },
  File: { backgroundColor: kindColor.file },
});
