import type { ColorFamily } from "@inkling/ingestion/colors";

// The color families each demo image covers, as the full app's palette job measures
// them from the same files. The preview has no worker, so it reads them from here.
export const seedColors: Record<string, readonly ColorFamily[]> = {
  "me-fuji-night": ["black", "blue", "brown"],
  "me-spidey-rain": ["black", "blue", "gray", "teal"],
  "me-lanterns": ["black", "brown", "gray", "orange"],
  "me-blossoms": ["pink", "red", "black"],
  "me-fuji-maple": ["black", "gray", "brown", "green", "red", "blue"],
  "me-anime-girl": ["gray", "white", "brown", "black", "pink"],
  "me-shoreline": ["gray", "black", "blue", "brown"],
  "me-optimus": ["gray", "black", "brown", "orange"],
  "me-canyon": ["black", "brown", "gray"],
  "me-batman": ["white", "gray", "black"],
  "me-branch": ["gray", "black", "green"],
  "me-anime-boy": ["white", "gray", "orange"],
  "me-building": ["gray", "brown", "black"],
  "me-spidey-mask": ["red", "gray", "black"],
  "me-valley": ["green", "gray", "black", "white"],
  "me-fort": ["gray", "green"],
  "me-mockups": ["white", "gray", "green", "black", "orange", "blue"],
  "me-cliffs": ["white", "gray", "black", "green"],
  "me-shark": ["gray", "black"],
  "me-silk": ["black", "gray"],
  "me-film-still": ["brown", "green", "gray", "black", "yellow"],
  "me-icons": ["white"],
  "me-f1": ["black", "gray"],
};
