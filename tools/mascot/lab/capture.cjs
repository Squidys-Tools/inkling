// Loads a lab page in Electron and saves a full-page screenshot.
// usage: electron capture.cjs <url> <out.png> [width] [height]
const { app, BrowserWindow } = require("electron");
const { writeFileSync } = require("node:fs");

const [url, out, width = "760", height = "900"] = process.argv.slice(2);

app.disableHardwareAcceleration();
app.whenReady().then(async () => {
  const window = new BrowserWindow({
    width: Number(width),
    height: Number(height),
    show: false,
    webPreferences: { offscreen: true },
  });
  await window.loadURL(url);
  for (let i = 0; i < 100; i++) {
    const ready = await window.webContents.executeJavaScript("Boolean(window.ready)");
    if (ready) break;
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
  await new Promise((resolve) => setTimeout(resolve, 300));
  const height_ = await window.webContents.executeJavaScript(
    "Math.ceil(document.body.scrollHeight)",
  );
  const width_ = await window.webContents.executeJavaScript("Math.ceil(document.body.scrollWidth)");
  window.setContentSize(Math.max(320, width_), Math.max(200, height_));
  await new Promise((resolve) => setTimeout(resolve, 300));
  const image = await window.webContents.capturePage();
  writeFileSync(out, image.toPNG());
  console.log(`${out} ${width_}x${height_}`);
  app.quit();
});
