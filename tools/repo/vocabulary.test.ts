// On screen a Space is a Pile; code and stored data keep "Space". Trails, which were saved
// searches, are gone. Old words have come back twice with a new interface, so CI reads every one.
import { expect, test } from "bun:test";
import { Glob } from "bun";
import path from "node:path";

const root = path.resolve(import.meta.dir, "../..");
const interfaces = [
  "apps/site/src/**/*.{ts,tsx}",
  "apps/extension/src/**/*.{ts,tsx}",
  "packages/inkling-ui/src/**/*.{ts,tsx}",
  "packages/inkling-library-core/src/**/*.{ts,tsx}",
  "crates/inkling-app-state/src/**/*.rs",
  "crates/inkling-views-*/src/**/*.rs",
  "crates/inkling-app/src/**/*.rs",
];

// The keyboard's space bar, outer space, a typeface and file imports.
const unrelated =
  /<Kbd>Space<\/Kbd>|"Space"|Esc or Space|Space (?:Agency|Science|Grotesk)|"\.\.?\/[^"\n]*"/g;
const comments = /\/\*[\s\S]*?\*\/|(?<![:\\])\/\/.*/g;
// Text a person can read: a quoted string, or the words between two JSX tags.
const shown = /"(?:[^"\\\n]|\\.)*"|`(?:[^`\\]|\\.)*`|(?<=[\w"}]>)[^<>{}();=]+(?=<\/)/g;
const oldName = /\bSpaces?\b|\b[Ss]mart [Ss]paces?\b|\bTrails?\b/;

const oldNames = (source: string) =>
  (source.replace(comments, "").replace(unrelated, "").match(shown) ?? []).filter((text) =>
    oldName.test(text),
  );

test("catches the old names in strings and between tags", () => {
  expect(oldNames(`label("Smart Space"); toast(\`Created Space \${name}\`);`)).toHaveLength(2);
  expect(oldNames(`<button>\n  Save as Space\n</button>`)).toHaveLength(1);
  expect(oldNames(`label("Save as Trail")`)).toHaveLength(1);
  expect(oldNames(`// A Smart Space\nconst kind: SpaceKind = space.kind; "Add to Pile"`)).toEqual(
    [],
  );
});

test("the interface says Pile, never Space or Trail", async () => {
  const found: string[] = [];
  for (const pattern of interfaces) {
    for await (const file of new Glob(pattern).scan({ cwd: root })) {
      if (/\.test\.|\/gen\//.test(file)) continue;
      for (const text of oldNames(await Bun.file(path.join(root, file)).text())) {
        found.push(`${file}: ${text.trim()} (say "Pile")`);
      }
    }
  }
  expect(found).toEqual([]);
});
