// Electron host for the render strips. `electron capture-sheets.cjs <bundle.js> <outDir>`
const { app, BrowserWindow } = require("electron");
const { writeFileSync, readFileSync, mkdirSync } = require("node:fs");

const [bundle, outDir] = process.argv.slice(2);
mkdirSync(outDir, { recursive: true });

app.commandLine.appendSwitch("ignore-gpu-blocklist");
app.commandLine.appendSwitch("enable-unsafe-swiftshader");
app.commandLine.appendSwitch("use-gl", "angle");
app.commandLine.appendSwitch("use-angle", "swiftshader");

app.whenReady().then(async () => {
  const window = new BrowserWindow({
    width: 900,
    height: 600,
    show: false,
    webPreferences: { offscreen: true },
  });
  writeFileSync(`${process.cwd()}/sheet-bundle.js`, readFileSync(bundle));
  writeFileSync(
    `${process.cwd()}/sheet.html`,
    `<!doctype html><meta charset="utf-8"><script type="module" src="sheet-bundle.js"></script>`,
  );
  await window.loadFile(`${process.cwd()}/sheet.html`);
  let ready = false;
  for (let i = 0; i < 100 && !ready; i++) {
    ready = await window.webContents
      .executeJavaScript("!!globalThis.__buildSheets")
      .catch(() => false);
    if (!ready) await new Promise((r) => setTimeout(r, 100));
  }
  const sheets = await window.webContents.executeJavaScript("globalThis.__buildSheets()");
  for (const [name, data] of Object.entries(sheets)) {
    writeFileSync(`${outDir}/${name}`, Buffer.from(String(data).split(",")[1], "base64"));
    console.log(`wrote ${outDir}/${name}`);
  }
  app.quit();
});
