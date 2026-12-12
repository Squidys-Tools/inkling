// Screenshot a production site page with the ink field on (or off).
// `electron site-shot.cjs <url> <out.png> [field: 1|0] [width] [height]`
const { app, BrowserWindow } = require("electron");
const { writeFileSync } = require("node:fs");

const [url, out, field = "1", width = "1280", height = "800"] = process.argv.slice(2);

app.commandLine.appendSwitch("ignore-gpu-blocklist");
app.commandLine.appendSwitch("enable-unsafe-swiftshader");
app.commandLine.appendSwitch("disable-dev-shm-usage");
app.commandLine.appendSwitch("no-sandbox");

app.whenReady().then(async () => {
  const window = new BrowserWindow({
    width: Number(width),
    height: Number(height),
    show: false,
    webPreferences: { offscreen: true, nodeIntegration: false, contextIsolation: true },
  });
  await window.loadURL(url);
  await new Promise((r) => setTimeout(r, 1500));
  await window.webContents.executeJavaScript(`localStorage.setItem('inkling.inkField','${field}')`);
  await window.loadURL(url);
  await new Promise((r) => setTimeout(r, 4000));
  // Nudge the pointer so the hero's follow gaze is not at its rest aim.
  window.webContents.sendInputEvent({ type: "mouseMove", x: 700, y: 300 });
  await new Promise((r) => setTimeout(r, 1200));
  const image = await window.webContents.capturePage();
  writeFileSync(out, image.toPNG());
  const info = await window.webContents.executeJavaScript(
    `JSON.stringify({canvases: [...document.querySelectorAll('canvas')].map(e=>[e.width,e.height]), field: typeof globalThis.__inklingFieldStats})`,
  );
  console.log(out, info);
  app.quit();
});
