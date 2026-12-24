// The whole app: background launch with one waiting capture; it quits by itself. usage: app.ts <runs> <parallel> <cmd...>
import { mkdtempSync, rmSync, writeFileSync, mkdirSync, readFileSync, symlinkSync } from "node:fs";
import { spawn } from "node:child_process"; import { once } from "node:events"; import { tmpdir } from "node:os"; import { join } from "node:path"; import { randomBytes } from "node:crypto";
const [runs, par, ...cmd] = process.argv.slice(2); const out: any[] = []; let next = 0;
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
async function run(i: number) {
  const lib = mkdtempSync(join(tmpdir(), "ia-")); mkdirSync(join(lib, "inbox"));
  if (process.env.MODELS) symlinkSync(process.env.MODELS, join(lib, "models"), "junction");
  writeFileSync(join(lib, "inbox", randomBytes(32).toString("hex") + ".json"), JSON.stringify({ version: 1, receivedAt: new Date().toISOString(), source: "browser extension", payload: { version: 1, kind: "note", text: `packaged sign-in smoke ${i}` } }));
  const child = spawn(cmd[0], [...cmd.slice(1), "--no-sandbox", "--background", `--user-data-dir=${lib}`], { stdio: "ignore", env: { ...process.env, ELECTRON_RUN_AS_NODE: undefined } });
  const timer = setTimeout(() => child.kill("SIGKILL"), 40000); const [code, sig] = await once(child, "exit"); clearTimeout(timer); await sleep(700);
  const log = readFileSync(join(lib, "logs/inkling.log"), "utf8"); rmSync(lib, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 });
  out.push({ code, sig, log, died: /worker process stopped/.test(log), closed: /library process closed/.test(log) });
}
await Promise.all(Array.from({ length: Number(par) }, async () => { while (next < Number(runs)) await run(next++); }));
console.log(`app runs=${out.length} workerCrashed=${out.filter((r) => r.died).length} notClosed=${out.filter((r) => !r.closed).length} badExit=${out.filter((r) => r.code !== 0).length}`);
const bad = out.find((r) => !r.closed) ?? out.find((r) => r.died) ?? out[0]; console.log(bad.log);
