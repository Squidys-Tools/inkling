import { expect, test } from "bun:test";
import {
  ecosystemCounts,
  filterLicenses,
  licenseCounts,
  type BomComponent,
  type BomEcosystem,
} from "./licenseList.ts";

const entry = (
  name: string,
  license: string,
  version: string | null = "1.0.0",
  ecosystem: BomEcosystem = "javascript",
): BomComponent => ({
  id: `${ecosystem}:${name}@${version ?? ""}`,
  name,
  version,
  ecosystem,
  license,
  sourceUrl: null,
  noticeText: "",
});

const entries: BomComponent[] = [
  entry("tokio", "MIT", "1.55.1", "rust"),
  entry("serde", "MIT OR Apache-2.0", "1.0.230", "rust"),
  entry("react", "MIT", "19.3.1", "javascript"),
  entry("dompurify", "MPL-2.0 OR Apache-2.0", "3.5.2", "javascript"),
  entry("bloub", "MIT", null, "asset"),
];

test("counts ecosystems and SPDX licenses accurately", () => {
  expect(ecosystemCounts(entries)).toEqual({ rust: 2, javascript: 2, asset: 1 });
  expect(licenseCounts(entries)).toEqual([
    ["MIT", 3],
    ["MIT OR Apache-2.0", 1],
    ["MPL-2.0 OR Apache-2.0", 1],
  ]);
  expect(licenseCounts(entries, "rust")).toEqual([
    ["MIT", 1],
    ["MIT OR Apache-2.0", 1],
  ]);
});

test.each([
  ["", [], "all" as const, ["tokio", "serde", "react", "dompurify", "bloub"]],
  ["  REACT ", [], "all" as const, ["react"]],
  ["1.55", [], "rust" as const, ["tokio"]],
  ["", ["MIT"], "rust" as const, ["tokio"]],
  ["", ["MIT"], "asset" as const, ["bloub"]],
  ["", ["MIT", "MIT OR Apache-2.0"], "rust" as const, ["tokio", "serde"]],
  ["dompurify", [], "rust" as const, []],
])("query %p licenses %p ecosystem %p", (query, licenses, ecosystem, names) => {
  expect(
    filterLicenses(entries, query, new Set(licenses), ecosystem).map((found) => found.name),
  ).toEqual(names);
});
