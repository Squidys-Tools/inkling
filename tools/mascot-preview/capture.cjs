// Electron host for the render strips: runs a browser bundle in a hidden window
// with real WebGL2 (SwiftShader on this box) and writes the sheet to a PNG.
// usage: electron capture.cjs <bundle.js> <out.png> [width] [height]
const { app, BrowserWindow } = require("electron");
const { writeFileSync, readFileSync } = require("node:fs");

const [bundle, out, width = "3600", height = "840"] = process.argv.slice(2);

const html = `<!doctype html><html><body style="margin:0;background:#1b1a18">
<script type="module" src="bundle.js"></script>
<script>
  const wait = async () => {
    for (let i = 0; i < 200; i++) {
      if (globalThis.__buildSheet) return;
      await new Promise((r) => setTimeout(r, 50));
    }
    throw new Error("bundle never loaded");
  };
  wait().then(() => { globalThis.__sheet = globalThis.__buildSheet(); globalThis.__done = true; });
</script></body></html>`;

app.disableHardwareAcceleration();
app.commandLine.appendSwitch("ignore-gpu-blocklist");
app.commandLine.appendSwitch("enable-unsafe-swiftshader");
app.commandLine.appendSwitch("use-gl", "angle");
app.commandLine.appendSwitch("use-angle", "swiftshader");

app.whenReady().then(async () => {
  const window = new BrowserWindow({
    width: Number(width),
    height: Number(height),
    show: false,
    webPreferences: { offscreen: true, nodeIntegration: false, contextIsolation: true },
  });
  const page = `${process.cwd()}/capture.html`;
  writeFileSync(page, html);
  writeFileSync(`${process.cwd()}/bundle.js`, readFileSync(bundle));
  await window.loadFile(page);
  let done = false;
  for (let i = 0; i < 200 && !done; i++) {
    done = await window.webContents.executeJavaScript("!!globalThis.__done").catch(() => false);
    if (!done) await new Promise((r) => setTimeout(r, 100));
  }
  console.log(
    "probe:",
    await window.webContents.executeJavaScript(
      "globalThis.__probeEyes ? globalThis.__probeEyes() : 'no probe'",
    ),
  );
  const data = await window.webContents.executeJavaScript("globalThis.__sheet");
  if (!data) {
    console.error("no sheet");
    app.exit(1);
    return;
  }
  writeFileSync(out, Buffer.from(data.split(",")[1], "base64"));
  console.log(`wrote ${out}`);
  app.quit();
});
