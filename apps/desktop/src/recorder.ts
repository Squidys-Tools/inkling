import { BrowserWindow, session, type WebContents } from "electron";
import { writeFile } from "node:fs/promises";

const FRAMES_PER_SECOND = 30;
/** A forgotten recording ends here, before it fills the memory it is kept in. */
const LONGEST = 3 * 60_000;

/**
 * Records a page to an MP4 file. Chromium's own recorder does the work in a second page that is
 * never shown, so it needs no FFmpeg and works where nothing is on a screen. Resolves once it
 * records; `ended` settles once the file is written.
 */
export async function recordPage(page: WebContents, file: string) {
  const recording = session.fromPartition("recorder");
  // Only a page from a secure origin may record.
  if (!recording.protocol.isProtocolHandled("app"))
    recording.protocol.handle(
      "app",
      () => new Response("", { headers: { "Content-Type": "text/html" } }),
    );
  recording.setDisplayMediaRequestHandler((_request, answer) => answer({ video: page.mainFrame }));
  const recorder = new BrowserWindow({
    show: false,
    webPreferences: { session: recording, offscreen: true, sandbox: true, contextIsolation: true },
  });
  const run = <Result>(script: string) =>
    recorder.webContents.executeJavaScript(script, true) as Promise<Result>;
  const [width, height] = BrowserWindow.fromWebContents(page)?.getContentSize() ?? [1280, 800];
  try {
    await recorder.loadURL("app://recorder/");
    await run(`(async () => {
      const video = {
        width: { ideal: ${width}, max: ${width} },
        height: { ideal: ${height}, max: ${height} },
        frameRate: ${FRAMES_PER_SECOND},
      };
      const stream = await navigator.mediaDevices.getDisplayMedia({ video });
      const type = "video/mp4;codecs=avc1.640028";
      globalThis.recorder = new MediaRecorder(stream, { mimeType: type, videoBitsPerSecond: 5e6 });
      globalThis.parts = [];
      recorder.ondataavailable = ({ data }) => parts.push(data);
      recorder.start();
    })()`);
  } catch (error) {
    recorder.destroy();
    throw error;
  }
  const { promise: stopped, resolve: stop } = Promise.withResolvers<void>();
  const limit = setTimeout(stop, LONGEST);
  async function finish() {
    await stopped;
    clearTimeout(limit);
    try {
      const video = await run<string>(`(async () => {
        await new Promise((stopped) => {
          recorder.onstop = stopped;
          recorder.stop();
        });
        const reader = new FileReader();
        await new Promise((read) => {
          reader.onload = read;
          reader.readAsDataURL(new Blob(parts));
        });
        return reader.result.slice(reader.result.indexOf(",") + 1);
      })()`);
      await writeFile(file, Buffer.from(video, "base64"));
    } finally {
      recorder.destroy();
    }
  }
  return { stop, ended: finish() };
}
