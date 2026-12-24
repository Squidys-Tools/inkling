// Manage one worktree-scoped verification instance of inkling's desktop app.
// Run `bun .claude/skills/verify-inkling/scripts/instance.ts <command>` from
// anywhere inside the worktree. State is under `.dev/`; evidence is under
// `.artifacts/` and survives cleanup.

import { spawn, spawnSync, type StdioOptions } from "node:child_process";
import { createHash } from "node:crypto";
import {
  closeSync,
  copyFileSync,
  existsSync,
  mkdirSync,
  openSync,
  readdirSync,
  readFileSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { Database } from "bun:sqlite";
import { basename, dirname, join, resolve } from "node:path";
import {
  cleanDev,
  devDir,
  listProcesses,
  liveOwned,
  mentionsDev,
  root,
  runHasLiveProcess,
  runStates,
  SETUP_VERIFY_GUID,
  SETUP_VERIFY_NAME,
  type RunState,
} from "./clean-dev.ts";
import { captureReceiverPorts } from "../../../../packages/contracts/src/capture.ts";
import { seedLibrary } from "../../../../tools/dev/seeded-library.ts";
import { packSetup } from "../../../../tools/installer/pack.ts";
import { buildInstallHelper } from "../../../../tools/repo/companion.ts";
import { textCaptureFingerprint } from "../../../../packages/library/src/storage/shared.ts";

const takeFlag = (args: string[], flag: string) => {
  const at = args.indexOf(flag);
  return at >= 0 && args.splice(at, 1).length > 0;
};
const takeOption = (args: string[], flag: string): string | undefined => {
  const at = args.indexOf(flag);
  return at >= 0 ? args.splice(at, 2)[1] : undefined;
};
function fail(message: string): never {
  console.error(`verify-inkling: ${message}`);
  process.exit(1);
}

const currentRun = () => {
  const runs = runStates().sort((a, b) => b.startedAt.localeCompare(a.startedAt));
  if (runs.length === 0) fail("no run found under .dev; start one with `launch`");
  return runs[0];
};

type Window = { id: string; pid: number; title: string };
type SnapshotNode = {
  ref_id?: string;
  role: string;
  name?: string;
  value?: unknown;
  states?: string[];
  available_actions?: string[];
  children?: SnapshotNode[];
};
type Reply<T> = { ok: boolean; data: T; error?: { disposition?: { retry?: string } } };

// Only the surfaces with no command or control id need agent-desktop; launch, doctor and the
// app's own API work without it.
const hasAgentDesktop = () => Bun.which("agent-desktop") !== null;

const agentDesktop = (run: RunState, args: string[], options: { stdio?: StdioOptions } = {}) =>
  spawnSync("agent-desktop", args, {
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
    env: { ...process.env, AGENT_DESKTOP_HOME: run.agentHome },
    ...options,
  });

// agent-desktop refuses private state an inherited extra principal can write; a worktree
// can carry such an ACL. Give `.dev` only this user, SYSTEM and Administrators before use.
const secureDevWindows = () => {
  if (process.platform !== "win32") return;
  const script = `
$ErrorActionPreference = "Stop"
$p = $env:INKLING_SECURE_DIR
$acl = New-Object System.Security.AccessControl.DirectorySecurity
$acl.SetAccessRuleProtection($true, $false)
$inherit = [System.Security.AccessControl.InheritanceFlags]::ContainerInherit -bor [System.Security.AccessControl.InheritanceFlags]::ObjectInherit
foreach ($account in @([Security.Principal.WindowsIdentity]::GetCurrent().Name, 'NT AUTHORITY\\SYSTEM', 'BUILTIN\\Administrators')) {
  $rule = New-Object System.Security.AccessControl.FileSystemAccessRule($account, 'FullControl', $inherit, [System.Security.AccessControl.PropagationFlags]::None, 'Allow')
  [void]$acl.AddAccessRule($rule)
}
(Get-Item -LiteralPath $p).SetAccessControl($acl)
`;
  const secured = spawnSync(
    "powershell.exe",
    [
      "-NoProfile",
      "-NonInteractive",
      "-EncodedCommand",
      Buffer.from(script, "utf16le").toString("base64"),
    ],
    { encoding: "utf8", env: { ...process.env, INKLING_SECURE_DIR: devDir } },
  );
  if (secured.status !== 0) throw new Error(`could not secure .dev: ${secured.stderr}`);
};

// The app's window id comes from list-windows, because several windows can identify as electron.exe.
const ourWindows = (run: RunState): Window[] => {
  if (!hasAgentDesktop()) return [];
  const listed = agentDesktop(run, ["list-windows"]);
  if (listed.status !== 0) return [];
  try {
    return (JSON.parse(listed.stdout) as Reply<Window[]>).data.filter(
      (w) => w.pid === run.electronPid,
    );
  } catch {
    return [];
  }
};

// The main window is recorded at launch: a native dialog (e.g. the screenshot screen picker) adds a second window with the same pid.
// Linux hides the main window for screenshot capture; while it is absent, never mistake that dialog for it.
const findWindowId = (run: RunState) => {
  const windows = ourWindows(run);
  if (run.windowId) return windows.some((w) => w.id === run.windowId) ? run.windowId : undefined;
  return windows[0]?.id;
};

const needWindowId = (run: RunState) =>
  findWindowId(run) ??
  fail(
    hasAgentDesktop()
      ? "agent-desktop sees no window for this run's electron pid; `command`, `state` and `snap` work without it"
      : "this needs agent-desktop, which is not on PATH; `command`, `state` and `snap` work without it",
  );

// WebView2 nests the setup page past agent-desktop's default depth of 10.
const depth = (run: RunState) => (run.installDir ? ["--max-depth", "25"] : []);

// A snapshot is read-only, so a failure agent-desktop marks retry:safe (os error 1175) is repeated.
const snapshotText = (run: RunState, windowId: string) => {
  for (let attempt = 0; attempt < 4; attempt++) {
    const snap = agentDesktop(run, [
      "snapshot",
      "--window-id",
      windowId,
      "-i",
      "--compact",
      "--timeout-ms",
      "10000",
      ...depth(run),
    ]);
    if (snap.stdout.includes('"ok":true')) return snap.stdout;
    if (!snap.stdout.includes('"retry":"safe"')) return "";
  }
  return "";
};

// A launch argument reaches Windows through cmd.exe, so only plain link characters pass.
const SAFE_LINK = /^inkling:\/\/capture\?url=[\w.~:/=+-]*$/u;

// Returns the pid of the launcher this run owns (cmd.exe on Windows, bun elsewhere); its tree is the app.
const startDetached = (library: string, logPath: string, extraArgs: string[] = []) => {
  // Linux containers and CI runners refuse Electron's sandbox; the smokes pass the same flag.
  const sandbox = process.platform === "linux" ? ["--no-sandbox"] : [];
  const app = ["tools/dev/dev-app.ts", `--user-data-dir=${library}`, ...sandbox, ...extraArgs];
  if (process.platform !== "win32") {
    const log = openSync(logPath, "w");
    const child = spawn(process.execPath, app, {
      cwd: root,
      detached: true,
      stdio: ["ignore", log, log],
    });
    child.unref();
    closeSync(log);
    return child.pid!;
  }
  // A plain spawn lets the app inherit the caller's stdout pipe, so any caller reading
  // to EOF hangs for the app's lifetime. Start-Process (ShellExecute) inherits nothing;
  // cmd does the log redirection.
  const inner = `""${process.execPath}" ${app.map((a) => `"${a}"`).join(" ")} > "${logPath}" 2>&1"`;
  const script = `(Start-Process -FilePath 'cmd.exe' -ArgumentList '/d /s /c ${inner.replaceAll("'", "''")}' -WorkingDirectory '${root.replaceAll("'", "''")}' -WindowStyle Hidden -PassThru).Id`;
  const started = spawnSync(
    "powershell.exe",
    ["-NoProfile", "-NonInteractive", "-Command", script],
    { encoding: "utf8" },
  );
  const pid = Number(started.stdout.trim());
  if (started.status !== 0 || !Number.isInteger(pid))
    throw new Error(`could not start the app: ${started.stderr}`);
  return pid;
};

const setupVerifyDir = join(root, ".artifacts", "setup-verify");
const unpackedApp = join(root, ".artifacts", "electron", "win-unpacked");

// The real win-unpacked app under another identity: its own appId, guid and uninstall name,
// no inkling:// handler and no shortcuts, so installing it never touches the user's install.
// The package name and shortcut name must differ too: NSIS caches itself in `<name>-updater`,
// and a failed install deletes `<shortcutName>.lnk` even when it creates no shortcuts.
const buildTestNsis = async (logPath: string) => {
  const nsisPath = join(setupVerifyDir, "inkling-setup-verify-nsis.exe");
  const asar = join(unpackedApp, "resources", "app.asar");
  if (!existsSync(asar)) throw new Error(`no packaged app at ${unpackedApp}; run \`bun run dist\``);
  const installerSourcePath = join(root, "build", "installer.nsh");
  const helperSources = readdirSync(join(root, "apps", "installer", "src")).map((name) =>
    join(root, "apps", "installer", "src", name),
  );
  const inputs = [asar, installerSourcePath, import.meta.path, ...helperSources].map(
    (p) => statSync(p).mtimeMs,
  );
  if (existsSync(nsisPath) && statSync(nsisPath).mtimeMs > Math.max(...inputs)) return nsisPath;
  mkdirSync(setupVerifyDir, { recursive: true });
  await buildInstallHelper();
  const companionRunValueDefine = '!define INKLING_COMPANION_RUN_VALUE "inkling companion"';
  const installerSource = readFileSync(installerSourcePath, "utf8");
  if (!installerSource.includes(companionRunValueDefine))
    throw new Error("build/installer.nsh no longer has the companion login value to isolate");
  const installerInclude = join(setupVerifyDir, "installer-verify.nsh");
  writeFileSync(
    installerInclude,
    installerSource.replace(
      companionRunValueDefine,
      '!define INKLING_COMPANION_RUN_VALUE "inkling companion setup verify"',
    ),
  );
  const build = JSON.parse(readFileSync(join(root, "package.json"), "utf8")).build;
  const config = {
    ...build,
    appId: "com.inkling.setup-verify",
    extraMetadata: { ...build.extraMetadata, name: SETUP_VERIFY_NAME },
    protocols: [],
    directories: { ...build.directories, output: setupVerifyDir },
    win: { ...build.win, artifactName: "inkling-setup-verify-nsis.${ext}" },
    nsis: {
      ...build.nsis,
      include: installerInclude,
      guid: SETUP_VERIFY_GUID,
      uninstallDisplayName: "inkling setup verify",
      shortcutName: "inkling setup verify",
      createDesktopShortcut: false,
      createStartMenuShortcut: false,
      runAfterFinish: false,
    },
  };
  const configPath = join(setupVerifyDir, "builder.json");
  writeFileSync(configPath, JSON.stringify(config, null, 2));
  const log = openSync(logPath, "w");
  const built = spawnSync(
    "bun",
    ["x", "electron-builder", "--publish", "never", "--win", "nsis", "--x64"].concat([
      "--prepackaged",
      unpackedApp,
      "--config",
      configPath,
    ]),
    { cwd: root, stdio: ["ignore", log, log] },
  );
  closeSync(log);
  if (built.status !== 0 || !existsSync(nsisPath))
    throw new Error(`test NSIS build failed; see ${logPath}`);
  return nsisPath;
};

// Built with a windows-gnu Rust toolchain the stub imports WebView2Loader.dll and dies at
// startup without it beside the exe (MSVC links the loader statically, as CI ships it).
const deployWebView2Loader = (exe: string) => {
  const buildDir = join(root, ".artifacts", "setup-target", "release", "build");
  const arch = process.arch === "arm64" ? "arm64" : "x64";
  const hits = existsSync(buildDir)
    ? readdirSync(buildDir)
        .flatMap((dir) => {
          const crate = join(buildDir, dir);
          if (dir.startsWith("webview2-com-sys-")) return [crate];
          if (dir !== "webview2-com-sys") return [];
          return readdirSync(crate).map((hash) => join(crate, hash));
        })
        .map((dir) => join(dir, "out", arch, "WebView2Loader.dll"))
        .filter((dll) => existsSync(dll))
    : [];
  if (hits.length === 0)
    throw new Error(`no WebView2Loader.dll under ${buildDir}; run \`bun run dist win\` first`);
  copyFileSync(hits[0], join(dirname(exe), "WebView2Loader.dll"));
};

const launchInstaller = async (flags: string[]) => {
  if (process.platform !== "win32") fail("--installer needs Windows");
  const livePids = new Set(liveOwned().map((p) => p.pid));
  if (runStates().some((s) => runHasLiveProcess(s, livePids)))
    fail("a verification run is already live in this worktree; run `cleanup` first");
  const cleared = await cleanDev();
  if (cleared.removed) console.error(`launch: cleared stale ${devDir}`);

  mkdirSync(devDir, { recursive: true });
  secureDevWindows();
  const runId = `${Date.now().toString(36)}-${Math.random().toString(16).slice(2, 6)}`;
  const base = join(devDir, "verify-inkling", runId);
  const installDir = join(base, "install");
  // NSIS takes /D= unquoted as the last argument, so the path cannot hold a space.
  if (/\s/u.test(installDir)) fail(`the worktree path has a space; NSIS cannot take ${installDir}`);
  const run: RunState = {
    runId,
    library: join(base, "library"),
    agentHome: join(base, "agent-desktop"),
    evidenceDir: join(root, ".artifacts", "verify-inkling", runId),
    seeded: false,
    startedAt: new Date().toISOString(),
    installDir,
  };
  mkdirSync(run.agentHome, { recursive: true });
  mkdirSync(run.evidenceDir, { recursive: true });
  writeFileSync(join(base, "run.json"), JSON.stringify(run, null, 2));

  try {
    console.error("launch: test-identity NSIS (cached until win-unpacked changes; log: build.log)");
    const setupExe = join(setupVerifyDir, "inkling-setup-verify.exe");
    // The previous run's setup window can still be letting go of the packed exe
    // after its process exits, so a rewrite that lands in that window fails EBUSY.
    const log = console.log;
    console.log = (...args: unknown[]) => console.error(...args);
    try {
      const nsisPath = await buildTestNsis(join(base, "build.log"));
      for (let attempt = 0; ; attempt++) {
        try {
          await packSetup({ nsisPath, unpackedDir: unpackedApp, outPath: setupExe });
          break;
        } catch (error) {
          const busy =
            (error as { code?: string }).code === "EBUSY" ||
            (error as Error).message?.includes("EBUSY");
          if (!busy || attempt >= 9) throw error;
          await Bun.sleep(1000);
        }
      }
    } finally {
      console.log = log;
    }
    deployWebView2Loader(setupExe);
    // A file where the install folder belongs makes NSIS fail, for the failed screen.
    if (flags.includes("--fail")) writeFileSync(installDir, "blocks the install folder\n");
    const script = `(Start-Process -FilePath '${setupExe.replaceAll("'", "''")}' -ArgumentList '/D=${installDir.replaceAll("'", "''")}' -PassThru).Id`;
    const started = spawnSync(
      "powershell.exe",
      ["-NoProfile", "-NonInteractive", "-Command", script],
      {
        encoding: "utf8",
        env: {
          ...process.env,
          INKLING_SETUP_DEV: base,
        },
      },
    );
    const pid = Number(started.stdout.trim());
    if (started.status !== 0 || !Number.isInteger(pid))
      throw new Error(`could not start the setup window: ${started.stderr}`);
    run.launcherPid = pid;
    run.electronPid = pid;
    writeFileSync(join(base, "run.json"), JSON.stringify(run, null, 2));

    // A freshly packed hundreds-of-MB exe can sit in an antivirus scan before its window appears.
    const deadline = Date.now() + 90_000;
    while (Date.now() < deadline) {
      await Bun.sleep(500);
      if (!listProcesses().some((p) => p.pid === pid))
        throw new Error("the setup window exited early");
      const windowId = findWindowId(run);
      if (windowId && snapshotText(run, windowId).includes('"Install"')) {
        run.windowId = windowId;
        writeFileSync(join(base, "run.json"), JSON.stringify(run, null, 2));
        console.log(JSON.stringify({ ready: true, ...run }, null, 2));
        return;
      }
    }
    throw new Error("the setup window did not show Install within 90s");
  } catch (error) {
    console.error(`verify-inkling: ${(error as Error).message}; cleaning up the failed launch`);
    await cleanDev().catch((cleanError: Error) =>
      console.error(`verify-inkling: ${cleanError.message}`),
    );
    process.exit(1);
  }
};

// Reads the stub's INKLING_SETUP_DEV samples for the latest install attempt: the bar at
// each tenth of its real duration (an even pace climbs about 10 points a row) and where it ended.
const progressReport = () => {
  const run = currentRun();
  const path = join(dirname(run.library), "progress.log");
  if (!existsSync(path)) fail(`no ${path}; click Install first`);
  const lines = readFileSync(path, "utf8").trim().split(/\r?\n/u);
  const attemptStart = lines.findLastIndex((l) => l.startsWith("start"));
  const attempt = lines.slice(Math.max(0, attemptStart));
  const samples = attempt
    .filter((l) => l.startsWith("sample") || l.startsWith("end"))
    .map((l) => ({
      ms: Number(/ms=(\d+)/u.exec(l)?.[1]),
      bar: Number(/bar=([\d.]+)/u.exec(l)?.[1]),
    }));
  const last = samples.at(-1);
  if (!last) fail("progress.log has no samples yet");
  const ended = attempt.some((l) => l.startsWith("end"));
  console.log(
    `${ended ? "finished" : "still running"} after ${(last.ms / 1000).toFixed(1)}s, bar at ${(last.bar * 100).toFixed(0)}%`,
  );
  for (let tenth = 1; tenth <= 10; tenth++) {
    const at = samples.findLast((s) => s.ms <= (last.ms * tenth) / 10) ?? samples[0];
    console.log(
      `  ${String(tenth * 10).padStart(3)}% of the time: bar ${(at.bar * 100).toFixed(0)}%`,
    );
  }
  console.log(`opened: ${attempt.includes("open") ? "yes (app not started: dev mode)" : "no"}`);
};

const verificationPdf = () => {
  const escapeText = (value: string) => value.replace(/[\\()]/gu, "\\$&");
  const content = (page: number) =>
    `BT /F1 24 Tf 72 720 Td (${escapeText(`Verification PDF page ${page}`)}) Tj ET`;
  const stream = (page: number) => {
    const body = content(page);
    return `<< /Length ${body.length} >>\nstream\n${body}\nendstream`;
  };
  const page = (number: number) =>
    `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents ${6 + number} 0 R >>`;
  const objects = [
    "<< /Type /Catalog /Pages 2 0 R >>",
    "<< /Type /Pages /Kids [4 0 R 5 0 R 6 0 R] /Count 3 >>",
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
    page(1),
    page(2),
    page(3),
    stream(1),
    stream(2),
    stream(3),
  ];
  let pdf = "%PDF-1.4\n";
  const offsets: number[] = [];
  objects.forEach((body, index) => {
    offsets.push(pdf.length);
    pdf += `${index + 1} 0 obj\n${body}\nendobj\n`;
  });
  const xref = pdf.length;
  pdf += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n`;
  for (const offset of offsets) pdf += `${String(offset).padStart(10, "0")} 00000 n \n`;
  pdf += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`;
  return Buffer.from(pdf, "binary");
};

const backfillSeedFingerprints = (library: string) => {
  const db = new Database(join(library, "library.sqlite3"));
  const rows = db
    .query<
      {
        id: string;
        kind: string;
        title: string | null;
        body: string | null;
        source_url: string | null;
        metadata: string;
      },
      []
    >(
      "SELECT id, kind, title, body, source_url, metadata FROM items WHERE kind IN ('note', 'quote') AND content_fingerprint IS NULL",
    )
    .all();
  const update = db.prepare("UPDATE items SET content_fingerprint = ? WHERE id = ?");
  for (const row of rows) {
    let metadata: Record<string, unknown> = {};
    try {
      metadata = JSON.parse(row.metadata);
    } catch {}
    const body =
      row.kind === "quote"
        ? typeof metadata.quoteText === "string"
          ? metadata.quoteText
          : (row.title ?? row.body ?? "")
        : (row.body ?? "");
    const fingerprint = textCaptureFingerprint(row.kind, body, row.source_url);
    if (fingerprint) update.run(fingerprint, row.id);
  }
  db.close();
};

const seedPdfFixture = (library: string) => {
  const itemDirectory = join(library, "assets", "items", "10");
  mkdirSync(itemDirectory, { recursive: true });
  writeFileSync(join(itemDirectory, "verification.pdf"), verificationPdf());
  const db = new Database(join(library, "library.sqlite3"));
  const row = db
    .query<{ metadata: string }, []>("SELECT metadata FROM items WHERE id = '10'")
    .get();
  if (!row) {
    db.close();
    throw new Error("seeded PDF item 10 is missing");
  }
  const metadata = { ...JSON.parse(row.metadata), pdfPageCount: 3 };
  db.prepare("UPDATE items SET local_asset_path = ?, metadata = ? WHERE id = '10'").run(
    "assets/items/10/verification.pdf",
    JSON.stringify(metadata),
  );
  db.close();
};

const writeInboxNote = (library: string, text: string, source: string) => {
  const intent = {
    version: 1,
    receivedAt: new Date().toISOString(),
    source,
    payload: { version: 1, kind: "note", text },
  };
  const inbox = join(library, "inbox");
  mkdirSync(inbox, { recursive: true });
  const digest = createHash("sha256").update(JSON.stringify(intent)).digest("hex");
  const path = join(inbox, `${digest}.json`);
  writeFileSync(path, `${JSON.stringify(intent, null, 2)}\n`);
  return path;
};

const requestInboxImport = async (run: RunState) => {
  const child = spawn(
    process.execPath,
    [
      "tools/dev/dev-app.ts",
      `--user-data-dir=${run.library}`,
      ...(process.platform === "linux" ? ["--no-sandbox"] : []),
      "--import-inbox",
    ],
    {
      cwd: root,
      detached: process.platform !== "win32",
      stdio: ["ignore", "pipe", "pipe"],
    },
  );
  let output = "";
  child.stdout?.on("data", (chunk) => (output += chunk));
  child.stderr?.on("data", (chunk) => (output += chunk));
  const exited = new Promise<number | null>((resolve) =>
    child.once("exit", (code) => resolve(code)),
  );
  const code = await Promise.race([exited, Bun.sleep(20_000).then(() => "timeout" as const)]);
  if (code === "timeout") {
    if (process.platform === "win32")
      spawnSync("taskkill", ["/PID", String(child.pid), "/T", "/F"]);
    else
      try {
        process.kill(-child.pid!, "SIGKILL");
      } catch {
        try {
          process.kill(child.pid!, "SIGKILL");
        } catch {}
      }
    fail(`the second-instance import request did not exit within 20s: ${output.slice(-800)}`);
  }
  if (code !== 0) fail(`the second-instance import request exited ${code}: ${output.slice(-800)}`);
  console.log("second instance exited 0; import requested");
};

const launch = async (flags: string[]) => {
  if (flags.includes("--installer")) return launchInstaller(flags);
  const withScreenshots = flags.includes("--screenshots");
  const withPdf = flags.includes("--pdf");
  const inboxAt = flags.indexOf("--inbox");
  const inboxNote = inboxAt < 0 ? undefined : flags[inboxAt + 1];
  if (inboxAt >= 0 && !inboxNote) fail("--inbox needs note text");
  if (withPdf && flags.includes("--empty")) fail("--pdf needs a seeded library");
  const linkAt = flags.indexOf("--link");
  const link = linkAt < 0 ? undefined : flags[linkAt + 1];
  if (linkAt >= 0 && !SAFE_LINK.test(link ?? ""))
    fail(`--link needs a plain inkling://capture?url=... link, got ${link ?? "nothing"}`);
  const livePids = new Set(liveOwned().map((p) => p.pid));
  const live = runStates().filter((s) => runHasLiveProcess(s, livePids));
  if (live.length > 0)
    fail("a verification run is already live in this worktree; run `cleanup` first");
  // Stale scratch from an earlier run goes first so `.dev` only ever holds one run.
  const cleared = await cleanDev();
  if (cleared.removed) console.error(`launch: cleared stale ${devDir}`);

  mkdirSync(devDir, { recursive: true });
  secureDevWindows();
  const runId = `${Date.now().toString(36)}-${Math.random().toString(16).slice(2, 6)}`;
  const base = join(devDir, "verify-inkling", runId);
  const library = join(base, "library");
  const agentHome = join(base, "agent-desktop");
  const evidenceDir = join(root, ".artifacts", "verify-inkling", runId);
  mkdirSync(agentHome, { recursive: true });
  mkdirSync(evidenceDir, { recursive: true });

  const seeded = !flags.includes("--empty");
  const run: RunState = {
    runId,
    library,
    agentHome,
    evidenceDir,
    seeded,
    startedAt: new Date().toISOString(),
  };
  writeFileSync(join(base, "run.json"), JSON.stringify(run, null, 2));

  try {
    if (seeded) {
      await seedLibrary(library);
      backfillSeedFingerprints(library);
      console.error(`launch: seeded demo library into ${library}`);
      if (withPdf) seedPdfFixture(library);
    }
    if (inboxNote) writeInboxNote(library, inboxNote, "companion startup verify");
    if (withScreenshots) {
      run.screenshotDir = join(base, "screenshots");
      mkdirSync(run.screenshotDir, { recursive: true });
      writeFileSync(
        join(library, "screenshot-import.json"),
        JSON.stringify({ enabled: true, folders: [{ directory: run.screenshotDir, seen: {} }] }) +
          "\n",
      );
    }
    if (!flags.includes("--skip-build")) {
      console.error("launch: bun run build:app (log: build.log)");
      const log = openSync(join(base, "build.log"), "w");
      const built = spawnSync("bun", ["run", "build:app"], {
        cwd: root,
        stdio: ["ignore", log, log],
      });
      closeSync(log);
      if (built.status !== 0) throw new Error(`build:app failed; see ${join(base, "build.log")}`);
    }
    run.launcherPid = startDetached(library, join(base, "electron.log"), link ? [link] : []);
    writeFileSync(join(base, "run.json"), JSON.stringify(run, null, 2));

    const deadline = Date.now() + 120_000;
    let windowDeadline = 0;
    while (Date.now() < deadline) {
      await Bun.sleep(1000);
      const table = listProcesses();
      if (!table.some((p) => p.pid === run.launcherPid))
        throw new Error(`launcher exited early; see ${join(base, "electron.log")}`);
      const main = table.find(
        (p) =>
          /electron/i.test(p.name || p.command) &&
          mentionsDev(p) &&
          // Off Windows the regex sees the launcher's whole command line, which can name electron.
          !p.command.includes("dev-app.ts") &&
          // The library service is the same binary, run as Node.
          !p.command.includes("service.mjs") &&
          !p.command.includes("--type="),
      );
      if (!main) continue;
      run.electronPid = main.pid;
      writeFileSync(join(base, "run.json"), JSON.stringify(run, null, 2));
      const route = await windowRoute(run);
      // The window answers `state` before its first paint, and `snap` only after it.
      if (route === undefined || (await driverRequest(run, "screenshot"))?.status !== 200) continue;
      windowDeadline ||= Date.now() + 15_000;
      const windowId = findWindowId(run);
      if (!windowId && hasAgentDesktop() && Date.now() < windowDeadline) continue;
      if (!windowId)
        console.error(
          `launch: ${hasAgentDesktop() ? "agent-desktop sees no window" : "agent-desktop is not on PATH"}; the steps that need it cannot run, everything else can`,
        );
      run.windowId = windowId;
      writeFileSync(join(base, "run.json"), JSON.stringify(run, null, 2));
      console.log(JSON.stringify({ ready: true, ...run, route }, null, 2));
      return;
    }
    throw new Error("the app's window did not answer `state` within 120s");
  } catch (error) {
    console.error(`verify-inkling: ${(error as Error).message}; cleaning up the failed launch`);
    await cleanDev().catch((cleanError: Error) =>
      console.error(`verify-inkling: ${cleanError.message}`),
    );
    process.exit(1);
  }
};

// The receiver belongs to the library service, not the window process. Its port is one of
// the extension's known ports when free, otherwise random, so find this run's service first
// and probe the known ports as a fallback (a wrong inkling there refuses this run's token).
const servicePids = (run: RunState) =>
  listProcesses()
    .filter(
      (p) =>
        mentionsDev(p) &&
        /(?:^|[\\/])service\.mjs\b/u.test(p.command) &&
        p.command.includes(run.library),
    )
    .map((p) => p.pid);

const stdoutText = (result: { stdout: unknown }) =>
  typeof result.stdout === "string" ? result.stdout : "";

const listeningPorts = (pid: number) => {
  if (process.platform === "win32") {
    const script = `Get-NetTCPConnection -OwningProcess ${pid} -ErrorAction SilentlyContinue | Where-Object { $_.LocalAddress -eq '127.0.0.1' -and $_.RemotePort -eq 0 } | Select-Object -ExpandProperty LocalPort`;
    const found = spawnSync(
      "powershell.exe",
      ["-NoProfile", "-NonInteractive", "-Command", script],
      {
        encoding: "utf8",
      },
    );
    return found.stdout.split(/\s+/).filter(Boolean).map(Number);
  }
  const lsof = spawnSync("lsof", ["-nP", "-a", "-p", String(pid), "-iTCP", "-sTCP:LISTEN"], {
    encoding: "utf8",
  });
  const ports = Array.from(stdoutText(lsof).matchAll(/127\.0\.0\.1:(\d+)\b/gu), (match) =>
    Number(match[1]),
  );
  if (ports.length > 0) return ports;
  const ss = spawnSync("ss", ["-ltnp"], { encoding: "utf8" });
  return stdoutText(ss)
    .split("\n")
    .flatMap((line) => {
      if (!line.includes(`pid=${pid},`)) return [];
      const match = /127\.0\.0\.1:(\d+)\b/u.exec(line);
      return match ? [Number(match[1])] : [];
    });
};

const receiverPorts = (run: RunState) => [
  ...new Set([...servicePids(run).flatMap(listeningPorts), ...captureReceiverPorts]),
];

// Posts one URL capture the way the browser extension does. The token is read from this run's library and never printed.
const postCapture = async (run: RunState, url: string) => {
  const token = readFileSync(join(run.library, "pairing_token"), "utf8").trim();
  const auth = { Authorization: `Bearer ${token}` };
  for (const port of receiverPorts(run)) {
    const base = `http://127.0.0.1:${port}`;
    const health = await fetch(`${base}/v1/health`, { headers: auth }).catch(() => null);
    if (!health?.ok) continue;
    const posted = await fetch(`${base}/v1/captures`, {
      method: "POST",
      headers: { ...auth, "Content-Type": "application/json" },
      body: JSON.stringify({ version: 1, kind: "page", url }),
    });
    return { status: posted.status, body: await posted.text() };
  }
  return null;
};

// The receiver's driver API (commands, state, screenshots), the app's own way to be driven.
// It probes with /v1/state, which is not rate-limited, unlike /v1/health. The token is never printed.
const driverRequest = async (run: RunState, path: string, init: RequestInit = {}) => {
  const token = readFileSync(join(run.library, "pairing_token"), "utf8").trim();
  const headers = { Authorization: `Bearer ${token}` };
  for (const port of receiverPorts(run)) {
    const base = `http://127.0.0.1:${port}/v1`;
    // A hung service must fail the probe, not hang the harness.
    const probe = await fetch(`${base}/state`, {
      headers,
      signal: AbortSignal.timeout(10_000),
    }).catch(() => null);
    if (!probe || (probe.status !== 200 && probe.status !== 409)) continue;
    if (path === "state") return probe;
    return fetch(`${base}/${path}`, { ...init, headers: { ...headers, ...init.headers } });
  }
  return null;
};

const liveRun = () => {
  const run = currentRun();
  if (!liveOwned().some((p) => p.pid === run.electronPid)) fail("this run's app is not running");
  return run;
};

// The window's route as its own driver reports it; undefined while no window answers.
const windowRoute = async (run: RunState): Promise<string | undefined> => {
  if (!existsSync(join(run.library, "pairing_token"))) return undefined;
  const answered = await driverRequest(run, "state");
  if (answered?.status !== 200) return undefined;
  const { route } = (await answered.json()) as { route?: unknown };
  return typeof route === "string" ? route : undefined;
};

const doctor = async () => {
  const run = currentRun();
  const table = new Map(listProcesses().map((p) => [p.pid, p]));
  const checks: { label: string; ok: boolean; detail: string }[] = [];
  const check = (label: string, ok: boolean, detail = "") => checks.push({ label, ok, detail });
  const launcher = run.launcherPid === undefined ? undefined : table.get(run.launcherPid);
  const main = run.electronPid === undefined ? undefined : table.get(run.electronPid);
  if (run.installDir) {
    check(
      "setup window pid alive and owns our .dev path",
      Boolean(main && mentionsDev(main)),
      `pid ${run.electronPid}`,
    );
    const windowId = findWindowId(run);
    check(
      "setup window found via agent-desktop list-windows",
      Boolean(windowId),
      String(windowId ?? ""),
    );
    if (windowId)
      check(
        'setup window snapshot shows "Minimize"',
        snapshotText(run, windowId).includes('"Minimize"'),
      );
    for (const c of checks)
      console.log(`${c.ok ? "PASS" : "FAIL"}  ${c.label}${c.detail ? `  (${c.detail})` : ""}`);
    console.log(`run ${run.runId}\ninstall ${run.installDir}\nevidence ${run.evidenceDir}`);
    process.exit(checks.every((c) => c.ok) ? 0 : 1);
  }
  check(
    "launcher pid alive and owns our .dev path",
    Boolean(launcher && mentionsDev(launcher)),
    `pid ${run.launcherPid}`,
  );
  check(
    "electron main pid alive and owns our .dev path",
    Boolean(main && mentionsDev(main)),
    `pid ${run.electronPid}`,
  );
  const databasePath = join(run.library, "library.sqlite3");
  let items = -1;
  try {
    const db = new Database(databasePath, { readonly: true });
    db.exec("PRAGMA busy_timeout = 5000");
    items = db
      .query<{ n: number }, []>("SELECT COUNT(*) AS n FROM items WHERE archived = 0")
      .get()!.n;
    db.close();
  } catch (error) {
    check("library database opens read-only", false, (error as Error).message);
  }
  if (items >= 0) check("library database opens read-only", true, `${items} active items`);
  const built = join(root, "dist", "desktop");
  check(
    "dist/desktop build present",
    existsSync(built),
    existsSync(built) ? `built ${statSync(built).mtime.toISOString()}` : built,
  );
  // Every `command`, `state` and `snap` goes through the driver, so a run that does not answer
  // cannot be driven, however healthy its processes look.
  const route = await windowRoute(run);
  check("the app's driver answers `state`", route !== undefined, route ?? "no window answered");
  const windowId = findWindowId(run);
  if (windowId || run.windowId)
    check(
      "window found via agent-desktop",
      Boolean(windowId) && snapshotText(run, windowId!).includes('"ok":true'),
      windowId ?? `${run.windowId} is gone`,
    );
  else
    console.log(
      `SKIP  ${hasAgentDesktop() ? "agent-desktop sees no window" : "agent-desktop is not on PATH"}: the steps that need it cannot run`,
    );
  for (const c of checks)
    console.log(`${c.ok ? "PASS" : "FAIL"}  ${c.label}${c.detail ? `  (${c.detail})` : ""}`);
  console.log(`run ${run.runId}\nlibrary ${run.library}\nevidence ${run.evidenceDir}`);
  process.exit(checks.every((c) => c.ok) ? 0 : 1);
};

const driverControlIds = async (run: RunState) => {
  const answered = await driverRequest(run, "state");
  if (!answered) fail("no receiver answered for this run");
  if (answered.status !== 200) fail(`state: ${answered.status} ${await answered.text()}`);
  const body: unknown = await answered.json();
  const controls =
    typeof body === "object" && body !== null ? Reflect.get(body, "controls") : undefined;
  if (!Array.isArray(controls)) fail("state: controls was not an array");
  return controls.flatMap((control) => {
    if (typeof control !== "object" || control === null) return [];
    const id = Reflect.get(control, "id");
    const enabled = Reflect.get(control, "enabled");
    return typeof id === "string" && enabled === true ? [id] : [];
  });
};

const [command, ...rest] = process.argv.slice(2);
switch (command) {
  case "launch":
    await launch(rest);
    break;
  case "doctor":
    await doctor();
    break;
  case "progress":
    progressReport();
    break;
  case "window": {
    console.log(needWindowId(currentRun()));
    break;
  }
  case "windows": {
    const run = currentRun();
    const main = findWindowId(run);
    for (const w of ourWindows(run))
      console.log(
        `${w.id}  ${w.id === main ? "main" : "other (dialog?)"}  ${JSON.stringify(w.title)}`,
      );
    break;
  }
  case "ad": {
    const run = currentRun();
    const args = rest.map((arg) => (arg === "{window}" ? needWindowId(run) : arg));
    if (!hasAgentDesktop()) needWindowId(run);
    const out = agentDesktop(run, args, { stdio: "inherit" });
    process.exit(out.status ?? 1);
    break;
  }
  case "ref": {
    // Prints one fresh ref for an exact role+name. Retries only errors agent-desktop marks retry:safe (nothing was delivered).
    const args = [...rest];
    const contains = takeFlag(args, "--contains");
    const within = takeOption(args, "--in");
    const windowOverride = takeOption(args, "--window");
    const [role, ...nameParts] = args;
    const name = nameParts.join(" ");
    if (!role || !name)
      fail(
        'usage: ref <role> <accessible name> [--contains] [--in <ref>] [--window <id>]  e.g. ref button "Save to library"',
      );
    const run = currentRun();
    const id = windowOverride ?? needWindowId(run);
    let last = "";
    for (let attempt = 0; attempt < 4; attempt++) {
      const found = agentDesktop(run, [
        "find",
        "--window-id",
        id,
        "--role",
        role,
        "--name",
        name,
        ...(contains ? [] : ["--exact"]),
        ...(within ? ["--root", within] : []),
      ]);
      last = found.stdout || found.stderr;
      try {
        const parsed = JSON.parse(found.stdout) as Reply<{ matches: { ref_id: string }[] }>;
        if (parsed.ok && parsed.data.matches.length === 1) {
          console.log(parsed.data.matches[0].ref_id);
          process.exit(0);
        }
        if (parsed.ok)
          fail(`${parsed.data.matches.length} matches for ${role} "${name}"; narrow it`);
        if (parsed.error?.disposition?.retry !== "safe") break;
      } catch {
        break;
      }
      await Bun.sleep(500);
    }
    fail(`no ref for ${role} "${name}": ${last.slice(0, 300)}`);
    break;
  }
  case "tree": {
    // Flat, greppable view of one snapshot: ref, role, name, value, actions. Extra args pass to `snapshot` (e.g. --surface menu).
    const run = currentRun();
    const args = [...rest];
    const id = takeOption(args, "--window") ?? needWindowId(run);
    type Snapshot = Reply<{ snapshot_id: string; tree: SnapshotNode }>;
    let parsed: Snapshot | undefined;
    for (let attempt = 0; attempt < 4; attempt++) {
      const snap = agentDesktop(run, [
        "snapshot",
        "--window-id",
        id,
        "-i",
        "--compact",
        "--timeout-ms",
        "10000",
        ...depth(run),
        ...args,
      ]);
      try {
        parsed = JSON.parse(snap.stdout) as Snapshot;
      } catch {
        fail(`snapshot gave no JSON: ${snap.stdout}${snap.stderr}`);
      }
      // A snapshot is read-only, so an error marked retry:safe (e.g. "atomic replace failed") is safe to repeat.
      if (parsed.ok || parsed.error?.disposition?.retry !== "safe") break;
      await Bun.sleep(500);
    }
    if (!parsed?.ok) {
      console.error(JSON.stringify(parsed?.error));
      process.exit(1);
    }
    console.log(`snapshot ${parsed.data.snapshot_id}`);
    const walk = (node: SnapshotNode) => {
      if (node.ref_id) {
        const value = node.value
          ? `  value=${JSON.stringify(String(node.value).slice(0, 120))}`
          : "";
        const states = node.states?.length ? `  states=${node.states.join("|")}` : "";
        console.log(
          `${node.ref_id}  ${node.role}  ${JSON.stringify(node.name ?? "")}${value}${states}  [${(node.available_actions ?? []).filter((a) => a !== "ScrollTo" && a !== "SetFocus").join(",")}]`,
        );
      }
      for (const child of node.children ?? []) walk(child);
    };
    walk(parsed.data.tree);
    break;
  }
  case "shot": {
    const run = currentRun();
    const name = rest[0];
    if (!name || !/^[\w.-]+$/.test(name)) fail("usage: shot <name> (letters, digits, dot, dash)");
    const id = needWindowId(run);
    const file = join(run.evidenceDir, name.endsWith(".png") ? name : `${name}.png`);
    const out = agentDesktop(run, ["screenshot", "--window-id", id, file]);
    if (out.status !== 0 || !existsSync(file))
      fail(`screenshot failed: ${out.stdout}${out.stderr}`);
    console.log(file);
    break;
  }
  case "db": {
    const run = currentRun();
    if (!rest[0]) fail('usage: db "<SELECT ...>"');
    const db = new Database(join(run.library, "library.sqlite3"), { readonly: true });
    db.exec("PRAGMA busy_timeout = 5000");
    console.log(JSON.stringify(db.query(rest[0]).all(), null, 2));
    db.close();
    break;
  }
  case "screenshot-folder": {
    const run = currentRun();
    if (!run.screenshotDir) fail("this run was not launched with --screenshots");
    console.log(run.screenshotDir);
    break;
  }
  case "drop-screenshot": {
    // Copies a file into the watched folder, or writes the probe PNG with `probe` as the source.
    const run = currentRun();
    if (!run.screenshotDir) fail("this run was not launched with --screenshots");
    const [source, givenName] = rest;
    if (!source) fail("usage: drop-screenshot <source-path|probe> [file name]");
    const name =
      givenName ?? (source === "probe" ? "Screenshot 2026-12-03 094500.png" : basename(source));
    if (name.includes("/") || name.includes("\\") || !/\.(png|jpe?g|webp)$/iu.test(name))
      fail("drop-screenshot needs a plain .png/.jpg/.jpeg/.webp file name");
    const target = join(run.screenshotDir, name);
    if (source === "probe") {
      writeFileSync(
        target,
        Buffer.from(
          "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==",
          "base64",
        ),
      );
    } else copyFileSync(resolve(source), target);
    console.log(target);
    break;
  }
  case "drop-inbox": {
    const run = currentRun();
    const [kind, ...parts] = rest;
    if (kind === "note") {
      const [text, source = "companion verify"] = parts;
      if (!text) fail("usage: drop-inbox note <text> [source]");
      console.log(writeInboxNote(run.library, text, source));
      break;
    }
    if (kind === "fixture") {
      const [name] = parts;
      if (!name || name !== basename(name)) fail("usage: drop-inbox fixture <fixture file name>");
      const source = join(root, "packages", "contracts", "fixtures", "inbox", name);
      if (!existsSync(source)) fail(`no inbox fixture named ${name}`);
      const inbox = join(run.library, "inbox");
      mkdirSync(inbox, { recursive: true });
      const target = join(inbox, name);
      copyFileSync(source, target);
      console.log(target);
      break;
    }
    fail("usage: drop-inbox note <text> [source] | drop-inbox fixture <fixture file name>");
    break;
  }
  case "import-inbox": {
    await requestInboxImport(liveRun());
    break;
  }
  case "inbox-files": {
    const run = currentRun();
    const names = (directory: string) =>
      existsSync(directory)
        ? readdirSync(directory, { withFileTypes: true })
            .filter((entry) => entry.isFile() || entry.isSymbolicLink())
            .map((entry) => entry.name)
            .sort()
        : [];
    const inbox = join(run.library, "inbox");
    console.log(
      JSON.stringify({ inbox: names(inbox), rejected: names(join(inbox, "rejected")) }, null, 2),
    );
    break;
  }
  case "capture": {
    // Feeds a URL to the app through its extension receiver, not the GUI.
    const run = currentRun();
    const url = rest[0];
    if (!url || !/^https?:\/\/\S+$/u.test(url)) fail("usage: capture <http(s) url>");
    if (!liveOwned().some((p) => p.pid === run.electronPid)) fail("this run's app is not running");
    const posted = await postCapture(run, url);
    if (!posted) fail("no extension receiver answered for this run");
    console.log(`${posted.status} ${posted.body}`);
    process.exit(posted.status === 201 ? 0 : 1);
    break;
  }
  case "click-await": {
    if (rest.length !== 1)
      fail("usage: click-await control=<id> | click-await control-prefix=<prefix>");
    const exact = rest[0].startsWith("control=") ? rest[0].slice("control=".length) : undefined;
    const prefix = rest[0].startsWith("control-prefix=")
      ? rest[0].slice("control-prefix=".length)
      : undefined;
    if ((exact === undefined) === (prefix === undefined) || exact === "" || prefix === "")
      fail("usage: click-await control=<id> | click-await control-prefix=<prefix>");
    const run = liveRun();
    const deadline = Date.now() + 10_000;
    for (;;) {
      const matches = (await driverControlIds(run)).filter((id) =>
        exact === undefined ? id.startsWith(prefix ?? "") : id === exact,
      );
      if (matches.length > 1)
        fail(`click-await: ${matches.length} reachable controls match ${rest[0]}`);
      const [control] = matches;
      if (control) {
        const posted = await driverRequest(run, "commands", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ command: "click", control }),
        });
        if (!posted) fail("no receiver answered for this run");
        console.error(`click-await: ${control}`);
        console.log(`${posted.status} ${await posted.text()}`);
        process.exit(posted.status === 202 ? 0 : 1);
      }
      if (Date.now() >= deadline) fail(`click-await: no enabled control matches ${rest[0]}`);
      await Bun.sleep(50);
    }
  }
  case "command": {
    // Runs an action from packages/contracts/src/shortcuts.ts without keys, focus or SendKeys.
    const [command, ...args] = rest;
    if (!command)
      fail(
        "usage: command <name> [field=value ...]  e.g. command openSettings / command navigate to=/trash / command type text='Verify Smart' / command press key=Enter mod=true",
      );
    const fields = Object.fromEntries(
      args.map((arg) => {
        const at = arg.indexOf("=");
        if (at < 1) fail(`expected field=value, got ${arg}`);
        const [name, value] = [arg.slice(0, at), arg.slice(at + 1)];
        // Only flags are booleans, so `type text=true` still types the word.
        const flag = ["mod", "shift", "alt", "confirm"].includes(name);
        return [name, flag && (value === "true" || value === "false") ? value === "true" : value];
      }),
    );
    const posted = await driverRequest(liveRun(), "commands", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ ...fields, command }),
    });
    if (!posted) fail("no receiver answered for this run");
    console.log(`${posted.status} ${await posted.text()}`);
    process.exit(posted.status === 202 ? 0 : 1);
    break;
  }
  case "state": {
    // What the window shows, as the app reports it: route, open dialogs, focus, rendered card ids.
    const answered = await driverRequest(liveRun(), "state");
    if (!answered) fail("no receiver answered for this run");
    if (answered.status !== 200) fail(`state: ${answered.status} ${await answered.text()}`);
    console.log(JSON.stringify(await answered.json(), null, 2));
    break;
  }
  case "snap": {
    // The window's own pixels from Electron's capturePage: no raising, focus or OS capture.
    const name = rest[0];
    if (!name || !/^[\w.-]+$/.test(name)) fail("usage: snap <name> (letters, digits, dot, dash)");
    const run = liveRun();
    const answered = await driverRequest(run, "screenshot");
    if (!answered) fail("no receiver answered for this run");
    if (answered.status !== 200) fail(`snap: ${answered.status} ${await answered.text()}`);
    const file = join(run.evidenceDir, name.endsWith(".png") ? name : `${name}.png`);
    writeFileSync(file, Buffer.from(await answered.arrayBuffer()));
    console.log(file);
    break;
  }
  case "press": {
    // Windows fallback for combos `ad press` cannot name (`,`, `/`, `?`, `\`, `-`, `=`, `+`):
    // WScript.Shell SendKeys after `focus-window` on the run's own window. Same combo syntax as
    // `ad press` (`press ctrl+comma`, `press shift+?`, `press ctrl+-`). The focus must succeed
    // first: SendKeys types into whatever window is foreground.
    if (process.platform !== "win32")
      fail(
        "press is the Windows fallback for punctuation keys; `ad press` takes xdotool names on Linux",
      );
    const run = currentRun();
    const combo = rest.join("+").toLowerCase();
    const tokens = combo.split("+").filter(Boolean);
    const key = tokens.pop();
    if (!key) fail("usage: press <combo>  e.g. press ctrl+comma / press shift+? / press ctrl+-");
    const named: Record<string, string> = {
      return: "{ENTER}",
      enter: "{ENTER}",
      escape: "{ESC}",
      esc: "{ESC}",
      tab: "{TAB}",
      space: " ",
      backspace: "{BS}",
      delete: "{DEL}",
      del: "{DEL}",
      home: "{HOME}",
      end: "{END}",
      pageup: "{PGUP}",
      pagedown: "{PGDN}",
      up: "{UP}",
      down: "{DOWN}",
      left: "{LEFT}",
      right: "{RIGHT}",
      comma: ",",
      period: ".",
      slash: "/",
      backslash: "\\",
      minus: "-",
      equal: "=",
      plus: "{+}",
      semicolon: ";",
      quote: "'",
      backquote: "`",
      question: "?",
      exclaim: "!",
    };
    for (let n = 1; n <= 12; n++) named[`f${n}`] = `{F${n}}`;
    const escapeChar = (char: string) => ("+^%~(){}[]".includes(char) ? `{${char}}` : char);
    const body = named[key] ?? (key.length === 1 ? escapeChar(key) : undefined);
    if (body === undefined) fail(`press: unknown key "${key}" (a name or a single character)`);
    const mods = new Set(tokens);
    for (const mod of mods)
      if (!["ctrl", "control", "shift", "alt"].includes(mod))
        fail(
          `press: modifier "${mod}" unsupported (ctrl/shift/alt only; cmd/win has no SendKeys form)`,
        );
    const keys =
      (mods.has("ctrl") || mods.has("control") ? "^" : "") +
      (mods.has("alt") ? "%" : "") +
      (mods.has("shift") ? "+" : "") +
      body;
    if (!liveOwned().some((p) => p.pid === run.electronPid))
      fail("this run's app is not running; press would type into the foreground window");
    const id = needWindowId(run);
    const focused = agentDesktop(run, ["focus-window", "--window-id", id]);
    if (focused.status !== 0)
      fail(`press: focus-window failed: ${focused.stdout}${focused.stderr}`);
    const script =
      `Start-Sleep -Milliseconds 150;` +
      `$w=New-Object -ComObject WScript.Shell;` +
      `$w.SendKeys('${keys.replace(/'/g, "''")}')`;
    const out = spawnSync("powershell", ["-NoProfile", "-Command", script], { encoding: "utf8" });
    if (out.status !== 0)
      fail(`press: SendKeys failed (${out.status}): ${out.stderr || out.stdout}`);
    console.log(JSON.stringify({ pressed: keys }));
    break;
  }
  case "cleanup": {
    try {
      const result = await cleanDev();
      console.log(`cleanup: ${result.note}`);
    } catch (error) {
      fail((error as Error).message);
    }
    break;
  }
  default:
    console.error(
      "usage: instance.ts launch [--empty] [--skip-build] [--screenshots] [--pdf] [--inbox <note text>] [--link <inkling://capture?url=...>] | launch --installer [--fail] | doctor | progress | window | windows | ref <role> <name> [--contains] [--in <ref>] [--window <id>] | tree [--window <id>] [snapshot args] | ad <args> | click-await control=<id> | click-await control-prefix=<prefix> | command <name> [field=value ...] | state | snap <name> | press <combo> | shot <name> | db <sql> | capture <url> | drop-inbox note <text> [source] | drop-inbox fixture <fixture file name> | import-inbox | inbox-files | screenshot-folder | drop-screenshot <source-path|probe> [file name] | cleanup",
    );
    process.exit(64);
}
