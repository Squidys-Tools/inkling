import { dlopen, FFIType, ptr } from "bun:ffi";
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import type { WindowState } from "@inkling/contracts/desktop";

// Three runs of the verify-inkling harness at once, beside a person at the same computer. On Windows
// it watches the desktop and fails if a window appears, or if the person's foreground window,
// pointer, keyboard or clipboard is touched. A run with `--show` then proves the watch, and that
// typing in its window leaves the person's focus alone.
const windows = process.platform === "win32";
const root = resolve(import.meta.dirname, "../..");
const script = join(root, ".claude/skills/verify-inkling/scripts/instance.ts");
const scratch = mkdtempSync(join(tmpdir(), "inkling-offscreen-"));

async function instance(args: string[], run?: string) {
  const none = { DISPLAY: undefined, WAYLAND_DISPLAY: undefined };
  const env = { ...process.env, ...none, ...(run ? { INKLING_RUN: run } : {}) };
  const child = Bun.spawn([process.execPath, script, ...args], {
    cwd: root,
    env,
    stdout: "pipe",
    stderr: "pipe",
    windowsHide: true,
  });
  const [out, error, code] = await Promise.all([
    new Response(child.stdout).text(),
    new Response(child.stderr).text(),
    child.exited,
  ]);
  assert.equal(code, 0, `instance.ts ${args.join(" ")} exited ${code}: ${error}${out}`);
  return out.trim();
}

const user32 = () =>
  dlopen("user32.dll", {
    GetForegroundWindow: { args: [], returns: FFIType.ptr },
    FindWindowExW: {
      args: [FFIType.ptr, FFIType.ptr, FFIType.ptr, FFIType.ptr],
      returns: FFIType.ptr,
    },
    IsWindowVisible: { args: [FFIType.ptr], returns: FFIType.i32 },
    GetWindowTextW: { args: [FFIType.ptr, FFIType.ptr, FFIType.i32], returns: FFIType.i32 },
    GetWindowThreadProcessId: { args: [FFIType.ptr, FFIType.ptr], returns: FFIType.u32 },
    SetForegroundWindow: { args: [FFIType.ptr], returns: FFIType.i32 },
    GetCursorPos: { args: [FFIType.ptr], returns: FFIType.i32 },
    GetLastInputInfo: { args: [FFIType.ptr], returns: FFIType.i32 },
    GetClipboardSequenceNumber: { args: [], returns: FFIType.u32 },
  }).symbols;

function watchDesktop() {
  const api = user32();
  type Handle = ReturnType<typeof api.GetForegroundWindow>;
  const describe = (window: Handle) => {
    const title = new Uint16Array(200);
    const length = api.GetWindowTextW(window, ptr(title), title.length);
    const pid = new Uint32Array(1);
    api.GetWindowThreadProcessId(window, ptr(pid));
    return `"${String.fromCharCode(...title.subarray(0, length))}" (window ${window}, pid ${pid[0]})`;
  };
  const visible = () => {
    const found: Handle[] = [];
    let at = api.FindWindowExW(null, null, null, null);
    while (at) {
      found.push(at);
      at = api.FindWindowExW(null, at, null, null);
    }
    return found.filter((window) => api.IsWindowVisible(window));
  };
  const read = () => {
    const point = new Int32Array(2);
    api.GetCursorPos(ptr(point));
    const input = new Uint32Array([8, 0]);
    api.GetLastInputInfo(ptr(input));
    return {
      foreground: describe(api.GetForegroundWindow()),
      pointer: point.join(","),
      "last key or click": String(input[1]),
      clipboard: String(api.GetClipboardSequenceNumber()),
    };
  };
  return {
    visible,
    describe,
    focus: api.SetForegroundWindow,
    foreground: api.GetForegroundWindow,
    /** Samples until stopped; the answer names everything that changed on the desktop. */
    start() {
      const before = read();
      const known = new Set(visible());
      const changes = new Set<string>();
      let samples = 0;
      const sample = () => {
        samples++;
        for (const [name, value] of Object.entries(read()))
          if (value !== Reflect.get(before, name)) changes.add(`${name}: ${value}`);
        for (const window of visible())
          if (!known.has(window)) changes.add(`new window: ${describe(window)}`);
      };
      const timer = setInterval(sample, 20);
      return () => {
        clearInterval(timer);
        sample();
        return { samples, before, changes: [...changes] };
      };
    },
  };
}

/** Someone's own window, in front and with the keyboard, as while they work. */
async function personsWindow(desktop: ReturnType<typeof watchDesktop>) {
  const title = "someone is working here";
  // An empty clipboard reads as 0, like one out of reach. A real person keeps what they copied.
  const copy = process.env.CI ? "[Windows.Forms.Clipboard]::SetText('theirs'); " : "";
  const form = `Add-Type -AssemblyName System.Windows.Forms; ${copy}$f = New-Object Windows.Forms.Form; $f.Text = '${title}'; $f.Controls.Add((New-Object Windows.Forms.TextBox)); $f.Add_Shown({ $f.Activate() }); [Windows.Forms.Application]::Run($f)`;
  // Not `windowsHide`, which hides a program's first window too.
  const shell = ["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", form];
  const child = spawn("powershell.exe", shell, { stdio: "ignore" });
  const deadline = Date.now() + 30_000;
  for (;;) {
    const mine = desktop.visible().find((window) => desktop.describe(window).includes(title));
    if (mine) desktop.focus(mine);
    await Bun.sleep(500);
    if (mine && desktop.foreground() === mine) return child;
    const front = desktop.describe(desktop.foreground());
    const seen = mine ? `stayed behind ${front}` : `never opened, in front is ${front}`;
    assert.ok(Date.now() < deadline, `the stand-in for a person's window ${seen}`);
  }
}

const driver = (run: string) => {
  const command = (...args: string[]) => instance(["command", ...args], run);
  const until = async (what: string, met: (state: WindowState) => boolean) => {
    const deadline = Date.now() + 20_000;
    for (;;) {
      const state = JSON.parse(await instance(["state"], run)) as WindowState;
      if (met(state)) return state;
      assert.ok(Date.now() < deadline, `${run}: ${what} never happened: ${JSON.stringify(state)}`);
      await Bun.sleep(100);
    }
  };
  const newest = async () => {
    const sql = "SELECT kind, title, body FROM items ORDER BY created_at DESC LIMIT 1";
    return JSON.parse(await instance(["db", sql], run))[0] as Record<string, string>;
  };
  const saved = async (what: string, met: (row: Record<string, string>) => boolean) => {
    const deadline = Date.now() + 20_000;
    while (!met(await newest())) {
      assert.ok(Date.now() < deadline, `${run}: ${what} was not saved`);
      await Bun.sleep(100);
    }
  };

  /** Typed keys, the one kind of input that used to raise the window. */
  const writeNote = async (text: string) => {
    await command("addNote");
    await until("the note page", ({ focus }) => focus?.name === "Note");
    await command("type", `text=${text}`);
    await command("press", "key=Enter", "mod=true");
    await saved("the typed note", ({ body }) => body === text);
    await until("the library", ({ route }) => route === "/");
  };
  return { command, until, saved, writeNote };
};

async function drive(run: string, word: string) {
  const { command, until, saved, writeNote } = driver(run);
  await instance(["record", word], run);
  await writeNote(`${word} typed offscreen`);

  const file = join(scratch, `${word}.txt`);
  writeFileSync(file, word);
  await command("addFile");
  await until("the file picker", ({ desktop }) => desktop?.picker !== null);
  await command("pick", `path=${file}`);
  await saved("the picked file", ({ title }) => title === `${word}.txt`);

  await command("setClipboard", `text=https://example.com/${word}`);
  await command("press", "key=v", "mod=true");
  await saved("the pasted link", ({ kind }) => kind === "url");

  await command("search");
  await until("the search field", ({ focus }) => focus?.name === "Search your library");
  await command("type", `text=${word}`);
  await command("press", "key=a", "mod=true");
  await command("press", "key=c", "mod=true");
  await until("the copy", ({ desktop }) => desktop?.clipboard === word);
  const png = await Bun.file(await instance(["snap", word], run)).bytes();
  const [width, height] = [16, 20].map((at) => new DataView(png.buffer).getUint32(at));
  assert.ok(width >= 1280 && height >= 800, `${run}: the picture is ${width} by ${height}`);
  const video = await Bun.file(await instance(["record", "--stop"], run)).bytes();
  assert.equal(new TextDecoder().decode(video.subarray(4, 8)), "ftyp", `${run}: not an MP4 file`);
  assert.ok(video.length > 50_000, `${run}: a video of ${video.length} bytes shows nothing`);
}

const launch = async (...flags: string[]) =>
  (JSON.parse(await instance(["launch", ...flags])) as { runId: string }).runId;

const desktop = windows ? watchDesktop() : undefined;
const person = desktop && (await personsWindow(desktop));
try {
  const stop = desktop?.start();
  const started = performance.now();
  const first = await launch();
  const runs = [first, ...(await Promise.all([launch("--skip-build"), launch("--skip-build")]))];
  const words = ["first", "second", "third"];
  await Promise.all(runs.map((run, at) => drive(run, words[at])));
  await Promise.all(runs.map((run) => instance(["cleanup"], run)));
  const seconds = ((performance.now() - started) / 1000).toFixed(1);
  console.log(`three runs side by side, built, driven and cleaned up in ${seconds} s`);
  if (desktop && stop) {
    const { samples, before, changes } = stop();
    if (process.env.CI) assert.notEqual(before.clipboard, "0", "the clipboard is out of reach");
    assert.deepEqual(changes, [], "the runs reached the person's desktop");
    console.log(`${samples} looks at the desktop, nothing changed: ${JSON.stringify(before)}`);

    const stopShown = desktop.start();
    const shown = await launch("--skip-build", "--show");
    await driver(shown).writeNote("typed in a window beside someone's work");
    const seen = stopShown().changes;
    assert.ok(seen.length > 0, "a shown run went unseen, so the watch proves nothing");
    assert.deepEqual(
      seen.filter((change) => !change.startsWith('new window: "inkling"')),
      [],
      "a shown run did more than open its window",
    );
    console.log(`with --show, typed in, the watch sees only its window: ${seen.join("; ")}`);

    const stopFront = desktop.start();
    const window = desktop.visible().find((at) => desktop.describe(at).startsWith('"inkling"'));
    if (window) desktop.focus(window);
    await Bun.sleep(1000);
    const front = stopFront().changes.filter((change) => change.startsWith("foreground"));
    assert.notDeepEqual(front, [], "a window coming to the front went unseen");
    console.log(`brought to the front, the watch sees that too: ${front.join("; ")}`);
    await instance(["cleanup"], shown);
  }
} finally {
  person?.kill();
  await instance(["cleanup", "--all"]).catch((error: Error) => console.error(error.message));
  rmSync(scratch, { recursive: true, force: true });
}
