import { expect, test } from "bun:test";
import { formatExportSummary, formatImportSummary, libraryFolder } from "./format.ts";

test.each([
  { items: 1, assetFiles: 1, skippedAssets: 0, text: "1 item · 1 file · 2.0 KB" },
  { items: 3, assetFiles: 0, skippedAssets: 0, text: "3 items · 0 files · 2.0 KB" },
  {
    items: 2,
    assetFiles: 5,
    skippedAssets: 1,
    text: "2 items · 5 files · 2.0 KB · 1 asset skipped",
  },
])("the export summary reads $text", ({ text, ...counts }) => {
  const report = {
    directory: "",
    archivedItems: 0,
    spaces: 0,
    databaseBytes: 1024,
    assetsBytes: 1024,
    ...counts,
  };
  expect(formatExportSummary(report)).toBe(text);
});

const nothingImported = {
  importedItems: 0,
  skippedDuplicateItems: 0,
  importedSpaces: 0,
  skippedDuplicateSpaces: 0,
  assetFiles: 0,
  unverifiedAssetFiles: 0,
};

test.each([
  [{}, "0 items restored · 0 Piles and Trails added"],
  [
    { importedItems: 1, importedSpaces: 1, skippedDuplicateItems: 2, assetFiles: 1 },
    "1 item restored · 1 Pile or Trail added · 2 existing items left unchanged · 1 file copied",
  ],
  [
    { skippedDuplicateSpaces: 1, unverifiedAssetFiles: 3 },
    "0 items restored · 0 Piles and Trails added · 1 existing Pile or Trail left unchanged · 3 files from an older export could not be verified",
  ],
])("the import summary for %o", (counts, text) => {
  expect(formatImportSummary({ ...nothingImported, ...counts })).toBe(text);
});

test.each([
  [
    "C:\\Users\\ada\\AppData\\Roaming\\inkling\\library.sqlite3",
    "C:\\Users\\ada\\AppData\\Roaming\\inkling",
  ],
  ["/home/ada/.config/inkling/library.sqlite3", "/home/ada/.config/inkling"],
])("the library folder of %s is %s", (databasePath, folder) => {
  expect(libraryFolder(databasePath)).toBe(folder);
});
