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
  expect(pkg.build.deb.afterRemove).toBe("build/linux/after-remove.tpl");
  expect(pkg.build.deb.appArmorProfile).toBeUndefined();
  expect(pkg.build.linux.executableArgs).toBeUndefined();
  const dist = await readFile(new URL("../../tools/repo/dist.ts", import.meta.url), "utf8");
  expect(dist).toContain('"--linux", "deb", "AppImage"');
});

test("the tray helper ships in packaged resources with its Linux tray runtime", async () => {
  expect(pkg.build.extraResources).toContainEqual({
    from: ".artifacts/electron-resources/companion",
    to: "companion",
    filter: ["**/*"],
  });
  expect(pkg.build.extraResources).toContainEqual({
    from: ".artifacts/electron-resources/library-service",
    to: "library-service",
    filter: ["**/*"],
  });
  // The Rust library service serves these to browsers, and cannot read inside app.asar.
  expect(pkg.build.asarUnpack).toContain("dist/renderer/**/*");
  const depends = pkg.build.deb.fpm.filter(
    (value: string, index: number) => index > 0 && pkg.build.deb.fpm[index - 1] === "--depends",
  );
  expect(depends).toContain("libayatana-appindicator3-1 | libappindicator3-1");
  const dist = await readFile(new URL("../../tools/repo/dist.ts", import.meta.url), "utf8");
  expect(dist).toContain("await buildCompanion()");
  expect(dist).toContain("await buildLibraryService()");
});

const macro = (nsis: string, name: string) => {
  const start = nsis.indexOf(`!macro ${name}\n`);
  expect(start).toBeGreaterThan(-1);
  return nsis.slice(start, nsis.indexOf("!macroend", start));
};

const installerScript = () =>
  readFile(new URL("../../build/installer.nsh", import.meta.url), "utf8").then((nsis) =>
    nsis.replaceAll("\r\n", "\n"),
  );

test("a Windows update that fails registers nothing and gives the user inkling back", async () => {
  const install = macro(await installerScript(), "customInstallFiles");
  const failure = install.slice(install.indexOf('${If} $R8 != "0"'), install.indexOf("    Quit"));
  expect(failure).toContain('recover --to "$INSTDIR"');
  expect(failure).toContain("!insertmacro inklingRestoreCompanion");
  expect(failure).toContain("${StdUtils.ExecShellAsUser}");
  expect(failure).toContain("SetErrorLevel $R8");
  // The old version goes only once the new one is in place, and only from another folder.
  expect(install.indexOf("    Quit")).toBeLessThan(
    install.indexOf("!insertmacro uninstallOldVersion"),
  );
  expect(install).toContain("${AndIf} $R8 != $INSTDIR");
  const patch = await readFile(
    new URL("../../patches/app-builder-lib@26.18.0.patch", import.meta.url),
    "utf8",
  );
  expect(patch).toContain("+!ifmacrodef customInstallFiles");
});

test("the Windows uninstaller closes the companion and removes only what the user leaves", async () => {
  const nsis = await installerScript();
  const close = macro(nsis, "inklingCloseCompanion");
  expect(close).toContain(
    'taskkill /F /IM "inkling-companion.exe" /IM "inkling-library.exe" /IM "inkling-command.exe"',
  );
  expect(close).toContain(
    "$$_.Name -in 'inkling-companion.exe','inkling-library.exe','inkling-command.exe'",
  );
  // A quote in the install path is doubled before PowerShell reads it.
  expect(close).toContain("${If} $R4 == `'`");
  expect(close).toContain("StrCpy $R7 \"$R7''\"");
  expect(close).toContain("$$_.Path.StartsWith($$resources, 'CurrentCultureIgnoreCase')");
  const uninstall = macro(nsis, "customUnInstall");
  expect(uninstall).toContain("!insertmacro inklingCloseCompanion");
  expect(uninstall).toContain("${IfNot} ${isUpdated}");
  expect(uninstall).toContain("DeleteRegValue HKEY_CURRENT_USER");
  // Going back to an older version runs this uninstaller as an update: it restores what it moved.
  const remove = macro(nsis, "customRemoveFiles");
  for (const code of [4, 5])
    expect(remove.slice(0, remove.indexOf(`SetErrorLevel ${code}`))).toEndWith(
      'Push ""\n      Call un.restoreFiles\n      Pop $R0\n      ',
    );
});

test("the patched Windows process check sees one install process and excludes the installer", async () => {
  const patchName = "app-builder-lib@26.18.0";
  expect(pkg.patchedDependencies[patchName]).toBe(`patches/${patchName}.patch`);
  const patch = await readFile(
    new URL(`../../patches/${patchName}.patch`, import.meta.url),
    "utf8",
  );
  expect(patch).toContain("if (@(Get-CimInstance -ClassName Win32_Process");
  expect(patch.split("$$_.ProcessId -ne $pid")).toHaveLength(3);
});

test("Debian removal stops the tray and the library service only when the package is removed", async () => {
  const script = await readFile(
    new URL("../../build/linux/after-remove.tpl", import.meta.url),
    "utf8",
  );
  expect(script).toContain("/opt/${sanitizedProductName}/resources/companion/inkling-companion");
  expect(script).toContain('"$COMPANION (deleted)"');
  expect(script).toContain("/resources/library-service/inkling-library");
  expect(script).toContain('"$LIBRARY (deleted)"');
  expect(script).toContain("/opt/${sanitizedProductName}/${executable}");
  expect(script).toContain("/dist/desktop/service.mjs");
  const firstCaseEnd = script.indexOf("esac", script.indexOf('case "${1:-}" in'));
  const stopCase = script.slice(script.indexOf('case "${1:-}" in'), firstCaseEnd);
  expect(stopCase).toContain("remove|purge|disappear");
  expect(stopCase).not.toContain("upgrade");
  expect(script).toContain("remove|purge");
  expect(script).toContain(".config/autostart/inkling-companion.desktop");
  expect(script).toContain("X-Inkling-Companion=true");
  expect(script).toContain("update-alternatives --remove");
  expect(script).toContain("apparmor_parser --remove");
});

// regression (38f86e7): electron-builder 26 prepends **/* to a files list holding only exclusions,
// so a platform block's own list packed the whole repository into app.asar.
test("only the top-level files list decides what is packed", () => {
  expect(pkg.build.files.slice(0, 4)).toEqual([
    "dist/desktop/**/*",
    "dist/renderer/**/*",
    "dist/page-reader/**/*",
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
