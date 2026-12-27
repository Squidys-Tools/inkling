// Manage one worktree-scoped verification instance of inkling's desktop app.
// Run `bun .claude/skills/verify-inkling/scripts/instance.ts <command>` from
// anywhere inside the worktree. State is under `.dev/`; evidence is under
// `.artifacts/` and survives cleanup.

import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  closeSync,
  copyFileSync,
  existsSync,
  mkdirSync,
  openSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { Database } from "bun:sqlite";
import { basename, dirname, join, resolve } from "node:path";
import {
  cleanDev,
  cleanRun,
  devDir,
  hidden,
  isAlive,
  listProcesses,
  mentions,
  pickRun,
  root,
  runDirectory,
  runIsLive,
  runStates,
  SETUP_VERIFY_GUID,
  SETUP_VERIFY_NAME,
  type RunState,
} from "./clean-dev.ts";
import { captureReceiverPorts } from "../../../../packages/contracts/src/capture.ts";
import { packSetup } from "../../../../tools/installer/pack.ts";
import { buildInstallHelper } from "../../../../tools/repo/companion.ts";

const takeFlag = (args: string[], flag: string) => {
  const at = args.indexOf(flag);
  return at >= 0 && args.splice(at, 1).length > 0;
};
function fail(message: string): never {
  console.error(`verify-inkling: ${message}`);
  process.exit(1);
}

const saveRun = (run: RunState) =>
  writeFileSync(join(runDirectory(run), "run.json"), JSON.stringify(run, null, 2));

const currentRun = () => {
  try {
    return pickRun(runStates(), process.env.INKLING_RUN);
  } catch (error) {
    fail((error as Error).message);
  }
};

// A launch argument reaches Windows through cmd.exe, so only plain link characters pass.
const SAFE_LINK = /^inkling:\/\/capture\?url=[\w.~:/=+-]*$/u;

// Unless a person asked to watch, the app paints offscreen: no window, no focus, no keys taken.
const appArguments = (run: RunState, extra: string[]) => [
  "tools/dev/dev-app.ts",
  `--user-data-dir=${run.library}`,
  run.shown ? "--unfocused" : "--offscreen",
  // Linux containers and CI runners refuse Electron's sandbox; the smokes pass the same flag.
  ...(process.platform === "linux" ? ["--no-sandbox"] : []),
  // The graphics process cannot start without a display, and a window it dies under never paints.
  ...(process.platform === "linux" && !run.shown
    ? ["--ozone-platform=headless", "--disable-gpu"]
    : []),
  ...extra,
];

// Returns the pid of the launcher this run owns (cmd.exe on Windows, bun elsewhere); its tree is the app.
const startDetached = (run: RunState, extraArgs: string[] = []) => {
  const logPath = join(runDirectory(run), "electron.log");
  const app = appArguments(run, extraArgs);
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
    { encoding: "utf8", ...hidden },
  );
  const pid = Number(started.stdout.trim());
  if (started.status !== 0 || !Number.isInteger(pid))
    throw new Error(`could not start the app: ${started.stderr}`);
  return pid;
};

// A run's folder, holding only what the run writes; ids sort by start time.
const createRun = (more: Partial<RunState>): RunState => {
  const runId = `${Date.now().toString(36)}-${Math.random().toString(16).slice(2, 6)}`;
  const run: RunState = {
    runId,
    library: join(devDir, "verify-inkling", runId, "library"),
    evidenceDir: join(root, ".artifacts", "verify-inkling", runId),
    seeded: false,
    startedAt: new Date().toISOString(),
    launchingPid: process.pid,
    ...more,
  };
  // The last run's cleanup can take the parent folder away while this makes it.
  for (let tries = 0; !existsSync(runDirectory(run)); tries++)
    try {
      mkdirSync(runDirectory(run), { recursive: true });
    } catch (error) {
      if (tries === 5) throw error;
    }
  mkdirSync(run.evidenceDir, { recursive: true });
  saveRun(run);
  return run;
};

const abandon = async (run: RunState, error: unknown): Promise<never> => {
  console.error(`verify-inkling: ${(error as Error).message}; cleaning up the failed launch`);
  await cleanRun(run).catch((cleanError: Error) =>
    console.error(`verify-inkling: ${cleanError.message}`),
  );
  process.exit(1);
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
    { cwd: root, stdio: ["ignore", log, log], ...hidden },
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
  // The setup window is real and takes focus, and only a person can click through it.
  if (!flags.includes("--show"))
    fail("--installer opens a real window that takes focus; add --show once the person agrees");
  if (runStates().some(runIsLive)) fail("another run is live in this worktree; clean it up first");
  await cleanDev();
  const run = createRun({ shown: true });
  const base = runDirectory(run);
  const installDir = (run.installDir = join(base, "install"));
  // NSIS takes /D= unquoted as the last argument, so the path cannot hold a space.
  if (/\s/u.test(installDir)) fail(`the worktree path has a space; NSIS cannot take ${installDir}`);
  saveRun(run);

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
        ...hidden,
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
    run.launchingPid = undefined;
    saveRun(run);

    // One that cannot open its window hands over to the plain installer, or exits at once.
    await Bun.sleep(3000);
    if (!isAlive(pid)) throw new Error("the setup window exited early");
    console.log(JSON.stringify({ ready: true, ...run }, null, 2));
  } catch (error) {
    await abandon(run, error);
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

const backfillSeedFingerprints = async (library: string) => {
  const { textCaptureFingerprint } =
    await import("../../../../packages/library/src/storage/shared.ts");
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
  const child = spawn(process.execPath, appArguments(run, ["--import-inbox"]), {
    cwd: root,
    detached: process.platform !== "win32",
    stdio: ["ignore", "pipe", "pipe"],
    ...hidden,
  });
  let output = "";
  child.stdout?.on("data", (chunk) => (output += chunk));
  child.stderr?.on("data", (chunk) => (output += chunk));
  const exited = new Promise<number | null>((resolve) =>
    child.once("exit", (code) => resolve(code)),
  );
  const code = await Promise.race([exited, Bun.sleep(20_000).then(() => "timeout" as const)]);
  if (code === "timeout") {
    if (process.platform === "win32")
      spawnSync("taskkill", ["/PID", String(child.pid), "/T", "/F"], hidden);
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

// Held while a launch builds the app: only one may, and the runs beside it wait.
const buildLock = join(devDir, "verify-inkling-build.pid");
const building = () => {
  let holder: string;
  try {
    holder = readFileSync(buildLock, "utf8");
  } catch {
    return false;
  }
  // Empty for the moment before its owner writes to it.
  return holder === "" || isAlive(Number(holder));
};
const releaseBuild = () => rmSync(buildLock, { force: true });
const claimBuild = () => {
  mkdirSync(devDir, { recursive: true });
  if (existsSync(buildLock) && !building()) releaseBuild();
  try {
    writeFileSync(buildLock, String(process.pid), { flag: "wx" });
    return true;
  } catch {
    return false;
  }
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
  const skipBuild = flags.includes("--skip-build");
  for (const old of runStates()) if (!runIsLive(old)) await cleanRun(old);
  // A build replaces the files the other runs load their pages from.
  if (!skipBuild) {
    if (!claimBuild())
      fail(
        "another launch is building this worktree. Add --skip-build to wait for it and run beside",
      );
    const live = runStates().map(({ runId }) => runId);
    if (live.length > 0) {
      releaseBuild();
      fail(
        `another run is live in this worktree (${live.join(", ")}). Add --skip-build to run beside it on the same build, or clean it up first`,
      );
    }
  }
  const seeded = !flags.includes("--empty");
  const run = createRun({
    seeded,
    shown: flags.includes("--show"),
  });
  const base = runDirectory(run);
  const { library } = run;

  try {
    if (seeded) {
      // Loaded here because they take most of a short command's time.
      const { seedLibrary } = await import("../../../../tools/dev/seeded-library.ts");
      await seedLibrary(library);
      await backfillSeedFingerprints(library);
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
    if (!skipBuild) {
      console.error("launch: bun run build:app (log: build.log)");
      const log = openSync(join(base, "build.log"), "w");
      const built = spawnSync("bun", ["run", "build:app"], {
        cwd: root,
        stdio: ["ignore", log, log],
        ...hidden,
      });
      closeSync(log);
      releaseBuild();
      if (built.status !== 0) throw new Error(`build:app failed; see ${join(base, "build.log")}`);
    }
    // One that started a moment earlier may still be building.
    while (building()) await Bun.sleep(250);
    run.launcherPid = startDetached(run, link ? [link] : []);
    run.launchingPid = undefined;
    saveRun(run);

    const deadline = Date.now() + 120_000;
    while (Date.now() < deadline) {
      await Bun.sleep(200);
      if (!isAlive(run.launcherPid))
        throw new Error(`launcher exited early; see ${join(base, "electron.log")}`);
      // Children carry `--type=`, and the service and its worker run as Node without this flag.
      run.electronPid ??= listProcesses().find(
        (p) =>
          mentions(p, base) &&
          p.command.includes("--enable-logging") &&
          !p.command.includes("dev-app.ts") &&
          !p.command.includes("--type="),
      )?.pid;
      if (!run.electronPid) continue;
      const route = await windowRoute(run);
      // The window answers `state` before its first paint, and `snap` only after it.
      if (route === undefined || (await driverRequest(run, "screenshot"))?.status !== 200) continue;
      saveRun(run);
      console.log(JSON.stringify({ ready: true, ...run, route }, null, 2));
      return;
    }
    throw new Error("the app's window did not answer `state` within 120s");
  } catch (error) {
    await abandon(run, error);
  }
};

// The receiver belongs to the library service, not the window process. Its port is one of
// the extension's known ports when free, otherwise random, so find this run's service first
// and probe the known ports as a fallback (a wrong inkling there refuses this run's token).
const servicePids = (run: RunState) =>
  listProcesses()
    .filter((p) => mentions(p, run.library) && /(?:^|[\\/])service\.mjs\b/u.test(p.command))
    .map((p) => p.pid);

const stdoutText = (result: { stdout: unknown }) =>
  typeof result.stdout === "string" ? result.stdout : "";

const listeningPorts = (pid: number) => {
  if (process.platform === "win32") {
    const script = `Get-NetTCPConnection -OwningProcess ${pid} -ErrorAction SilentlyContinue | Where-Object { $_.LocalAddress -eq '127.0.0.1' -and $_.RemotePort -eq 0 } | Select-Object -ExpandProperty LocalPort`;
    const found = spawnSync(
      "powershell.exe",
      ["-NoProfile", "-NonInteractive", "-Command", script],
      { encoding: "utf8", ...hidden },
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

// The receiver's driver API (commands, state, screenshots) and its captures, the app's own way to
// be driven. Finding the port lists processes and sockets, a second or more on Windows, so the run
// remembers it. Only this run's inkling takes its token, which is never printed.
const driverRequest = async (run: RunState, path: string, init: RequestInit = {}) => {
  const token = readFileSync(join(run.library, "pairing_token"), "utf8").trim();
  const headers = { Authorization: `Bearer ${token}`, ...init.headers };
  // The app closes idle connections, and a request on one it is closing fails with a reset.
  const keepalive = false;
  const at = (port: number) => `http://127.0.0.1:${port}/v1`;
  // A hung service must fail the request, not hang the harness; a capture may take 45 s to save.
  const patience = () => AbortSignal.timeout(init.method === "POST" ? 60_000 : 10_000);
  if (run.port) {
    const request = { ...init, headers, keepalive, signal: patience() };
    const answered = await fetch(`${at(run.port)}/${path}`, request).catch(
      (error: { code?: string }) => {
        // Never repeat an action that may have been delivered; refused says it was not.
        if (init.method === "POST" && error.code !== "ConnectionRefused") throw error;
        return null;
      },
    );
    if (answered && answered.status !== 401 && answered.status !== 403) return answered;
  }
  for (const port of receiverPorts(run)) {
    const signal = AbortSignal.timeout(10_000);
    const probe = await fetch(`${at(port)}/state`, { headers, keepalive, signal }).catch(
      () => null,
    );
    if (probe?.status !== 200 && probe?.status !== 409) continue;
    run.port = port;
    saveRun(run);
    return path === "state"
      ? probe
      : fetch(`${at(port)}/${path}`, { ...init, headers, keepalive, signal: patience() });
  }
  return null;
};

const post = (run: RunState, path: string, body: object) =>
  driverRequest(run, path, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });

const liveRun = () => {
  const run = currentRun();
  if (!isAlive(run.electronPid)) fail("this run's app is not running");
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
      Boolean(main && mentions(main)),
      `pid ${run.electronPid}`,
    );
    for (const c of checks)
      console.log(`${c.ok ? "PASS" : "FAIL"}  ${c.label}${c.detail ? `  (${c.detail})` : ""}`);
    console.log(`run ${run.runId}\ninstall ${run.installDir}\nevidence ${run.evidenceDir}`);
    process.exit(checks.every((c) => c.ok) ? 0 : 1);
  }
  check(
    "launcher pid alive and owns our .dev path",
    Boolean(launcher && mentions(launcher)),
    `pid ${run.launcherPid}`,
  );
  check(
    "electron main pid alive and owns our .dev path",
    Boolean(main && mentions(main)),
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
    const url = rest[0];
    if (!url || !/^https?:\/\/\S+$/u.test(url)) fail("usage: capture <http(s) url>");
    const posted = await post(liveRun(), "captures", { version: 1, kind: "page", url });
    if (!posted) fail("no extension receiver answered for this run");
    console.log(`${posted.status} ${await posted.text()}`);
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
        const posted = await post(run, "commands", { command: "click", control });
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
    // Runs an action from packages/contracts/src/shortcuts.ts without the computer's keyboard, pointer or focus.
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
    const posted = await post(liveRun(), "commands", { ...fields, command });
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
    // The window's own pixels from Electron's capturePage, shown or not.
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
  case "record": {
    // A video of the window, recorded by the app itself.
    const run = liveRun();
    const recording = async () => {
      const answered = await driverRequest(run, "state");
      return answered?.status === 200 ? (await answered.json()).desktop?.recording : undefined;
    };
    const until = async (what: string, wanted: string | null) => {
      const deadline = Date.now() + 20_000;
      while ((await recording()) !== wanted) {
        if (Date.now() >= deadline) fail(`record: it never ${what}; see electron.log`);
        await Bun.sleep(100);
      }
    };
    if (takeFlag(rest, "--stop")) {
      if (!run.recording) fail("record: nothing was recorded in this run");
      // Declined when it already ended by itself, at its longest.
      await post(run, "commands", { command: "stopRecording" });
      await until("ended", null);
      if (!existsSync(run.recording)) fail("record: the video was lost; see electron.log");
      console.log(run.recording);
      break;
    }
    const name = rest[0];
    if (!name || !/^[\w.-]+$/.test(name)) fail("usage: record <name> | record --stop");
    if (run.shown) fail("record: only an offscreen run records; this one was launched with --show");
    const file = join(run.evidenceDir, name.endsWith(".mp4") ? name : `${name}.mp4`);
    const posted = await post(run, "commands", { command: "record", path: file });
    if (posted?.status !== 202) fail("record: the window took no recording; is one running?");
    await until("started", file);
    run.recording = file;
    saveRun(run);
    console.log(file);
    break;
  }
  case "cleanup": {
    try {
      const everything = takeFlag(rest, "--all") || runStates().length === 0;
      const result = await (everything ? cleanDev() : cleanRun(currentRun()));
      console.log(`cleanup: ${result.note}`);
    } catch (error) {
      fail((error as Error).message);
    }
    break;
  }
  default:
    console.error(
      "usage: instance.ts launch [--show] [--empty] [--skip-build] [--screenshots] [--pdf] [--inbox <note text>] [--link <inkling://capture?url=...>] | launch --installer --show [--fail] | doctor | progress | click-await control=<id> | click-await control-prefix=<prefix> | command <name> [field=value ...] | state | snap <name> | record <name> | record --stop | db <sql> | capture <url> | drop-inbox note <text> [source] | drop-inbox fixture <fixture file name> | import-inbox | inbox-files | screenshot-folder | drop-screenshot <source-path|probe> [file name] | cleanup [--all]. INKLING_RUN=<run id> picks a run when several are live",
    );
    process.exit(64);
}
