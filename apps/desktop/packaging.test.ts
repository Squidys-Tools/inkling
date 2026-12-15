import { expect, test } from "bun:test";
import { readFile } from "node:fs/promises";

const pkg = JSON.parse(await readFile(new URL("../../package.json", import.meta.url), "utf8"));

test("Desktop packaging preserves platform identity and distribution targets", async () => {
  expect(pkg.build.win).toMatchObject({ icon: "build/icon.ico", target: ["nsis"] });
  expect(pkg.build.extraResources).toContainEqual({ from: "build/icon.ico", to: "icon.ico" });
  expect(pkg.build.extraResources).toContainEqual({ from: "build/icon.png", to: "icon.png" });
  expect(pkg.build.mac.icon).toBe("build/icon.icns");
  expect(pkg.build.linux.target).toEqual(["deb", "AppImage"]);
  expect(pkg.build.linux.icon).toBe("build/icon.png");
  expect(pkg.build.deb.afterInstall).toBeUndefined();
  expect(pkg.build.deb.afterRemove).toBeUndefined();
  expect(pkg.build.deb.appArmorProfile).toBeUndefined();
  expect(pkg.build.linux.executableArgs).toBeUndefined();
  const dist = await readFile(new URL("../../tools/repo/dist.ts", import.meta.url), "utf8");
  expect(dist).toContain('"--linux", "deb", "AppImage"');
});

test("the capture companion ships in packaged resources with its Linux tray runtime", async () => {
  expect(pkg.build.extraResources).toContainEqual({
    from: ".artifacts/electron-resources/companion",
    to: "companion",
    filter: ["**/*"],
  });
  const depends = pkg.build.deb.fpm.filter(
    (value: string, index: number) => index > 0 && pkg.build.deb.fpm[index - 1] === "--depends",
  );
  expect(depends).toContain("libayatana-appindicator3-1 | libappindicator3-1");
  const dist = await readFile(new URL("../../tools/repo/dist.ts", import.meta.url), "utf8");
  expect(dist).toContain("await buildCompanion()");
});

// regression (38f86e7): electron-builder 26 prepends **/* to a files list holding only exclusions,
// so a platform block's own list packed the whole repository into app.asar.
test("only the top-level files list decides what is packed", () => {
  expect(pkg.build.files.slice(0, 3)).toEqual([
    "dist/desktop/**/*",
    "dist/renderer/**/*",
    "package.json",
  ]);
  for (const platform of ["win", "mac", "linux"]) expect(pkg.build[platform].files).toBeUndefined();
});

// regression: GitHub renames an uploaded "inkling Setup x.exe" to "inkling.Setup.x.exe", while the
// update feed keeps naming "inkling-Setup-x.exe", so Windows updates downloaded a 404.
test("every installer name is safe to upload and to name in an update feed", () => {
  for (const platform of ["win", "mac", "linux"])
    expect(pkg.build[platform].artifactName).toMatch(
      /^\$\{name\}-\$\{version\}-[\w${}-]+\.\$\{ext\}$/,
    );
});

// Effect is bundled into each process, so a runtime dependency on it would ship a second, unused
// copy in node_modules, and an external `@effect/*` would load a second Effect.
test("Effect is bundled, not shipped as a runtime dependency", () => {
  expect(
    Object.keys(pkg.dependencies).filter(
      (name) => name === "effect" || name.startsWith("@effect/"),
    ),
  ).toEqual([]);
});

test("desktop identity and capture scheme agree", () => {
  expect(pkg.desktopName).toBe("inkling.desktop");
  expect(pkg.build.linux.syncDesktopName).toBe(true);
  expect(pkg.build.linux.desktop.entry.StartupWMClass).toBe("inkling");
  expect(pkg.build.linux.desktop.entry.MimeType).toBe("x-scheme-handler/inkling;");
  expect(pkg.build.protocols[0].schemes).toContain("inkling");
});

test("sharp WASM dependency is pinned with the Linux Electron-only patch", async () => {
  expect(pkg.dependencies.sharp).toBe("0.35.6");
  expect(pkg.dependencies["@img/sharp-wasm32"]).toBe(pkg.dependencies.sharp);
  const patch = await readFile(
    new URL(`../../${pkg.patchedDependencies["sharp@0.35.6"]}`, import.meta.url),
    "utf8",
  );
  expect(patch).toContain("a/dist/sharp.cjs");
  expect(patch).toContain("a/dist/sharp.mjs");
  expect(patch.match(/process\.platform === 'linux' && process\.versions\.electron/g)).toHaveLength(
    2,
  );
  expect(patch.match(/require\('@img\/sharp-wasm32\/sharp\.node'\)/g)).toHaveLength(2);
});
