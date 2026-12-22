import { cp, mkdir, mkdtemp, readdir, readFile, writeFile } from "node:fs/promises";
import { existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { seedLibrary } from "../dev/seeded-library.ts";
import { connect, pageTarget } from "../smoke/cdp.ts";

const out = resolve("out");
await mkdir(out, { recursive: true });
const run = async (command: string[], env: Record<string, string> = {}) => {
  const child = Bun.spawn(command, { env: { ...process.env, ...env }, stdout: "pipe", stderr: "pipe" });
  const [stdout, stderr, code] = await Promise.all([new Response(child.stdout).text(), new Response(child.stderr).text(), child.exited]);
  return { code, text: (stdout + stderr).trim() };
};
const ps = (file: string, ...args: string[]) => run(["powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", file, ...args]);
const screen = (name: string) => ps("tools/tmp/screen.ps1", join(out, name));
const step = (name: string, value: unknown = "") => console.log(`\n### ${name}\n${typeof value === "string" ? value : JSON.stringify(value, null, 1)}`);
const attempt = async (name: string, work: () => Promise<unknown>) => {
  try { step(name, (await work()) ?? "done"); } catch (error) { step(`${name} FAILED`, String((error as Error).stack ?? error)); process.exitCode = 1; await screen(`failed-${name.replaceAll(/\W+/g, "-")}.png`); }
};

const electronOut = ".artifacts/electron";
const setup = join(electronOut, (await readdir(electronOut)).find((name) => name.startsWith("inkling-setup-"))!);
await attempt("install", async () => {
  const { code } = await run([resolve(setup), "/S"]);
  return `code ${code}\n${await readFile(join(tmpdir(), "inkling-setup.log"), "utf8")}`;
});
const installed = join(process.env.LOCALAPPDATA!, "Programs/inkling");
const exe = join(installed, "inkling.exe");
const userPath = async () => (await run(["reg", "query", "HKCU\\Environment", "/v", "Path"])).text;
const before = await userPath();
step("user PATH before", before);

const fake = await mkdtemp(join(tmpdir(), "fake-agents-"));
await writeFile(join(fake, "claude.cmd"), `@echo off\r\necho.\r\necho [stand-in for Claude Code] prompt: %*\r\necho %*>"${fake}\\seen.txt"\r\nnode -e "console.log('stdin is a terminal:', process.stdin.isTTY === true)" >>"${fake}\\seen.txt"\r\nset ELECTRON_RUN_AS_NODE >>"${fake}\\seen.txt" 2>&1\r\nset /p TYPED=Type something: \r\necho typed=%TYPED%>>"${fake}\\seen.txt"\r\n`);
process.env.PATH = `${fake};${process.env.PATH}`;

const library = await mkdtemp(join(tmpdir(), "inkling library é "));
await seedLibrary(library);
const env = { ...process.env } as Record<string, string>;
let port = 9411;
const open = async (directory = library) => {
  port++;
  const app = Bun.spawn([exe, `--user-data-dir=${directory}`, `--remote-debugging-port=${port}`], { env, stdout: "ignore", stderr: "ignore" });
  return { app, port };
};
const until = async (page: Awaited<ReturnType<typeof connect>>, expression: string) => {
  for (let i = 0; i < 100; i++) { if (await page.evaluate<boolean>(expression)) return; await Bun.sleep(200); }
  throw new Error(expression);
};
const shoot = async (page: Awaited<ReturnType<typeof connect>>, name: string) => {
  const { data } = await page.send<{ data: string }>("Page.captureScreenshot", { format: "png" });
  await writeFile(join(out, name), Buffer.from(data, "base64"));
};
const click = (page: Awaited<ReturnType<typeof connect>>, id: string) => page.evaluate(`document.querySelector('[data-control="${id}"]').click()`);

const first = await open();
await attempt("settings", async () => {
  const page = await connect(await pageTarget(first.port));
  await until(page, `!!document.querySelector('[data-control="settings"], [data-control="welcome-start-empty"]')`);
  await page.evaluate(`document.querySelector('[data-control="welcome-start-empty"]')?.click()`);
  await until(page, `!!document.querySelector('[data-control="settings"]')`);
  await Bun.sleep(3000);
  await click(page, "settings");
  await until(page, `!!document.querySelector('[data-control="copy-report"]')`);
  await Bun.sleep(800);
  await page.evaluate(`document.querySelector('[data-control="copy-report"]').scrollIntoView({ block: "end" })`);
  await Bun.sleep(500);
  await shoot(page, "settings.png");
  step("page text", await page.evaluate(`document.body.innerText`));
  if (await page.evaluate(`/triage/i.test(document.documentElement.outerHTML)`)) throw new Error("triage on the page");
  await click(page, "copy-report");
  await Bun.sleep(1000);
  await shoot(page, "settings-copied.png");
  await page.evaluate(`window.inkling.window.close()`);
  await first.app.exited;
});
const byPath = join(installed, "resources/bin/inkling.cmd");
await attempt("help and path add", async () => {
  const help = await run(["cmd.exe", "/d", "/c", byPath]);
  const add = await run(["powershell.exe", "-NoProfile", "-Command", '& "$env:LOCALAPPDATA\\Programs\\inkling\\resources\\bin\\inkling.cmd" path add']);
  const again = await run(["cmd.exe", "/d", "/c", byPath, "path", "add"]);
  return [help.text, add.code, add.text, again.text, await userPath()].join("\n---\n");
});
await attempt("triage in a terminal window", async () => {
  const value = /REG_\w+\s+(.*)$/mu.exec(await userPath())![1].trim();
  const folder = value.split(";").find((entry) => entry.toLowerCase().includes("inkling"))!;
  Bun.spawn(["cmd.exe", "/d", "/c", "start", "inkling triage", "cmd.exe", "/d", "/k", "inkling", "triage", "--library-directory", library], { env: { ...process.env, PATH: `${folder};${process.env.PATH}` } });
  await Bun.sleep(9000);
  await screen("terminal.png");
  step("enter", (await ps("tools/tmp/enter.ps1", "inkling triage", "{ENTER}")).text);
  await Bun.sleep(3000);
  step("type", (await ps("tools/tmp/enter.ps1", "inkling triage", "hello{ENTER}")).text);
  await Bun.sleep(2500);
  await screen("terminal-agent.png");
  return existsSync(join(fake, "seen.txt")) ? await readFile(join(fake, "seen.txt"), "utf8") : "nothing";
});
await attempt("command in a new terminal", async () => {
  const value = /REG_\w+\s+(.*)$/mu.exec(await userPath())![1].trim();
  const folder = value.split(";").find((entry) => entry.toLowerCase().includes("inkling"))!;
  const PATH = `${folder};${process.env.PATH}`;
  const version = await run(["cmd.exe", "/d", "/c", "inkling", "--version"], { PATH });
  const triage = await run(["cmd.exe", "/d", "/c", "inkling", "triage", "--library-directory", library], { PATH });
  const powershell = await run(["powershell.exe", "-NoProfile", "-Command", "inkling --version"], { PATH });
  const context = /^\s*(\S.*inkling-triage-\S+)$/mu.exec(triage.text)?.[1];
  return [version.text, powershell.text, triage.text, context ? await readFile(join(context.trim(), "context.md"), "utf8") : "no context"].join("\n---\n");
});
await attempt("second and third run", async () => {
  await Bun.sleep(1500);
  const second = await open();
  await pageTarget(second.port);
  await Bun.sleep(4_000);
  await run(["taskkill", "/F", "/T", "/PID", String(second.app.pid)]);
  await Bun.sleep(1500);
  const third = await open();
  const page = await connect(await pageTarget(third.port));
  await Bun.sleep(4000);
  await page.evaluate(`window.inkling.window.close()`);
  await third.app.exited;
});
await attempt("library that cannot open", async () => {
  const broken = await mkdtemp(join(tmpdir(), "inkling-broken-"));
  await cp(join(library, "library.sqlite3"), join(broken, "library.sqlite3"));
  const db = new DatabaseSync(join(broken, "library.sqlite3"));
  db.exec("PRAGMA user_version = 99");
  db.close();
  const app = await open(broken);
  await Bun.sleep(8000);
  await screen("cannot-open.png");
  step("its log", await readFile(join(broken, "logs/inkling.log"), "utf8"));
  await run(["taskkill", "/F", "/T", "/PID", String(app.app.pid)]);
});
await attempt("uninstall", async () => {
  await run([join(installed, "Uninstall inkling.exe"), "/S"]);
  for (let i = 0; i < 60 && existsSync(exe); i++) await Bun.sleep(1000);
  await Bun.sleep(3000);
  const after = await userPath();
  if (after !== before) throw new Error(`PATH not restored:\n${after}`);
  return `gone: ${!existsSync(exe)}, PATH as before`;
});
for (const name of await readdir(join(library, "logs"))) step(name, await readFile(join(library, "logs", name), "utf8"));
