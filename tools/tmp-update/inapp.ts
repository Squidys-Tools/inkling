// Updates the installed app through its own updater, from a loopback feed: old -> n1 -> n2.
import { createHash } from "node:crypto";
import { existsSync, readFileSync, writeFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { connect, pageTarget } from "../smoke/cdp.ts";
const [oldExe, dir] = process.argv.slice(2) as [string, string];
const INST = join(process.env.LOCALAPPDATA!, "Programs", "inkling");
const EXE = join(INST, "inkling.exe");
const LOG = join(process.env.TEMP!, "inkling-setup.log");
const v = { n1: "0.1.1-nightly.20261224.1", n2: "0.1.1-nightly.20261224.2" };
const name = (version: string) => `inkling-${version}-win-x64.exe`;
let offered: keyof typeof v = "n1";
let sent = 0;
const hash = (f: string) => createHash("sha512").update(readFileSync(f)).digest("base64");
const server = Bun.serve({ port: 0, idleTimeout: 120, async fetch(req) {
  const path = decodeURIComponent(new URL(req.url).pathname).slice(1);
  if (path.endsWith(".yml")) {
    const f = join(dir, `${offered}.exe`);
    return new Response(JSON.stringify({ version: v[offered], releaseDate: new Date().toISOString(), files: [{ url: name(v[offered]), sha512: hash(f), size: statSync(f).size }] }));
  }
  const map = path.endsWith(".blockmap");
  const key = Object.entries(v).find(([, version]) => path.startsWith(name(version)))?.[0];
  const file = key ? join(dir, `${key}.exe${map ? ".blockmap" : ""}`) : path.startsWith("inkling-") ? join(dir, `old.exe${map ? ".blockmap" : ""}`) : "";
  if (!file || !existsSync(file)) { console.log("404", path); return new Response("", { status: 404 }); }
  const range = /bytes=(\d+)-(\d+)?/.exec(req.headers.get("range") ?? "");
  const size = statSync(file).size;
  if (range) { const a = Number(range[1]), b = range[2] ? Number(range[2]) : size - 1; sent += b - a + 1;
    return new Response(Bun.file(file).slice(a, b + 1), { status: 206, headers: { "content-range": `bytes ${a}-${b}/${size}`, "content-length": String(b - a + 1) } }); }
  sent += size; return new Response(Bun.file(file));
} });
const lib = [...new Bun.Glob("node_modules/.bun/app-builder-lib*/node_modules/app-builder-lib/out/targets/blockmap/blockmap.js").scanSync({ cwd: process.cwd(), dot: true })][0]!;
const { buildBlockMap } = await import(join(process.cwd(), lib));
for (const key of ["n1", "n2"]) await buildBlockMap(join(dir, `${key}.exe`), "gzip", join(dir, `${key}.exe.blockmap`), {});
const T0 = () => performance.now();
async function start(port: number) { Bun.spawn([EXE, `--remote-debugging-port=${port}`], { cwd: process.env.TEMP, stdout: "ignore", stderr: "ignore" }); return connect(await pageTarget(port, 60_000)); }
const kill = async () => { await Bun.spawn(["taskkill", "/F", "/IM", "inkling.exe"], { stdout: "ignore", stderr: "ignore" }).exited; await Bun.sleep(1000); };
await Bun.spawn([oldExe, "/S"]).exited;
for (const step of ["n1", "n2"] as const) {
  offered = step; sent = 0;
  writeFileSync(join(INST, "resources", "app-update.yml"), `provider: generic\nurl: http://127.0.0.1:${server.port}\nchannel: nightly\nuseMultipleRangeRequest: false\nupdaterCacheDirName: inkling-updater\n`);
  let page = await start(9400 + (step === "n1" ? 1 : 2));
  await Bun.sleep(5000);
  const state = async () => page.evaluate<any>(`window.inkling.updates.state()`);
  await page.evaluate(`window.inkling.updates.setChannel("nightly").then(()=>1)`);
  const t = T0(); await page.evaluate(`window.inkling.updates.check().then(()=>1)`);
  console.log(step, "check", JSON.stringify(await state()));
  await page.evaluate(`window.inkling.updates.download().then(()=>1)`);
  console.log(step, "downloaded", ((T0() - t) / 1000).toFixed(1), "s", (sent / 1e6).toFixed(1), "MB sent", JSON.stringify(await state()));
  const appLog = join(process.env.APPDATA!, "com.inkling.library", "logs", "inkling.log");
  await Bun.sleep(step === "n2" ? 6000 : 0);
  if (step === "n2") {
    const asar = join(INST, "resources", "app.asar");
    const holder = Bun.spawn(["python", "-c", `import ctypes,time;k=ctypes.WinDLL('kernel32');k.CreateFileW.restype=ctypes.c_void_p;print(k.CreateFileW(r'${asar}',0x80000000,1,None,3,0,None),flush=True);time.sleep(25)`], { stdout: "inherit" });
    await Bun.sleep(1500); const f = T0(); const before = existsSync(appLog) ? readFileSync(appLog, "utf8").length : 0;
    page.evaluate(`void window.inkling.updates.install(${JSON.stringify(v[step])})`).catch(() => {});
    let back = false; while (T0() - f < 60_000) { if (/window shown/.test(readFileSync(appLog, "utf8").slice(before))) { back = true; break; } await Bun.sleep(100); }
    console.log("blocked update: old version back", back, ((T0() - f) / 1000).toFixed(1), "s"); if (!back) process.exitCode = 1;
    console.log(readFileSync(appLog, "utf8").slice(before)); console.log(readFileSync(LOG, "utf8"));
    await holder.exited; await kill();
    const again = await start(9410); page.close(); page = again; await Bun.sleep(4000);
    await page.evaluate(`window.inkling.updates.check().then(()=>1)`); console.log("state", JSON.stringify(await state()));
    await page.evaluate(`window.inkling.updates.download().then(()=>1)`); await Bun.sleep(5000);
  }
  const i = T0(); page.evaluate(`void window.inkling.updates.install(${JSON.stringify(v[step])})`).catch(() => {});
  const want = `version=${v[step]}`; let shown = false;
  while (T0() - i < 45_000) { const text = existsSync(appLog) ? readFileSync(appLog, "utf8") : ""; const at = text.lastIndexOf(want); if (at > 0 && text.indexOf("window shown", at) > 0) { shown = true; break; } await Bun.sleep(50); }
  console.log(step, "install to window", ((T0() - i) / 1000).toFixed(2), "s", shown);
  const front = await Bun.$`python -c ${"import ctypes,time\nu=ctypes.WinDLL('user32')\nseen=[]\nend=time.time()+8\nwhile time.time()<end:\n b=ctypes.create_unicode_buffer(200);u.GetWindowTextW(u.GetForegroundWindow(),b,200)\n if not seen or seen[-1]!=b.value: seen.append(b.value)\n time.sleep(.05)\nprint(seen)"}`.nothrow().text();
  console.log("foreground:", front.trim());
  if (step === "n2" && /installer/i.test(front)) { console.log("FAIL an installer window came up"); process.exitCode = 1; }
  await Bun.sleep(8000);
  console.log(await Bun.$`powershell -NoProfile -Command "Get-ChildItem HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall | Get-ItemProperty | ? DisplayName -like '*inkling*' | % DisplayVersion; Get-Process inkling* | select Name,Id,StartTime,MainWindowTitle | ft; Test-Path '${INST}\.update'"`.text());
  console.log(existsSync(LOG) ? readFileSync(LOG, "utf8") : "no setup log");
  if (existsSync(appLog)) console.log(readFileSync(appLog, "utf8").split("\n").slice(-32).join("\n"));
  if (!shown) { console.log(await Bun.$`powershell -NoProfile -Command "Get-CimInstance Win32_Process | ? Name -like '*inkling*' | select ProcessId,ParentProcessId,CommandLine | fl; Get-ChildItem ${INST}\\.update -Recurse -ErrorAction SilentlyContinue | select FullName,Length | ft"`.nothrow().text()); process.exitCode = 1; process.exit(1); }
  await Bun.sleep(4000); await kill();
}
await server.stop(true); process.exit();
