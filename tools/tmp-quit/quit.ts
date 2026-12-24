// usage: bun quit.ts <inkling exe> <service.mjs> <runs> <parallel> <delays csv ms> [note]
import { mkdtempSync, rmSync, writeFileSync, mkdirSync } from "node:fs";
import { spawn } from "node:child_process";
import { createConnection } from "node:net";
import { once } from "node:events";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomBytes } from "node:crypto";
const { createPeer } = await import("../../packages/rpc-electron/src/peer.ts");
const { socketPort } = await import("../../packages/rpc-electron/src/socket-port.ts");
const { greetService } = await import("../../apps/desktop/src/service/handshake.ts");
const { serviceAddress, serviceToken, prepareSocketDirectory } = await import("../../apps/desktop/src/service/address.ts");
const [exe, script, runs, par, delays, note] = process.argv.slice(2);
const ds = delays.split(",").map(Number);
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
async function run(i: number) {
  const lib = mkdtempSync(join(tmpdir(), "iq-"));
  const delay = ds[i % ds.length];
  if (note) { mkdirSync(join(lib, "inbox")); writeFileSync(join(lib, "inbox", randomBytes(32).toString("hex") + ".json"),
    JSON.stringify({ version: 1, receivedAt: new Date().toISOString(), source: "browser extension", payload: { version: 1, kind: "note", text: `smoke ${i} ` + "ink and paper ".repeat(Number(note)) } })); }
  const address = serviceAddress(lib); const token = await serviceToken(lib); await prepareSocketDirectory(address, lib);
  const t0 = Date.now();
  const child = spawn(exe, [script, "--library-directory", lib, "--app-version", "0.1.0", "--build", "x", "--pictures-directory", lib, "--app-executable", "/bin/true", "--packaged"],
    { cwd: lib, stdio: "ignore", detached: true, env: { ...process.env, ELECTRON_RUN_AS_NODE: "1", INKLING_LOG_STARTED: String(t0) } });
  let err = "", last: any;  child.on("exit", (c, s) => (err += `exit ${c} ${s}`));
  const gone = once(child, "exit");
  let peer: any; const logs: string[] = []; let loaded = Promise.withResolvers<void>(); let n = 0;
  for (;;) { const s = createConnection(address); try { await once(s, "connect"); const p = socketPort(s); await greetService(p, token, "host");
      peer = createPeer(p, { log: ({ source, record }: any) => { logs.push(`${record.time - t0} ${source} ${record.event} ${JSON.stringify(record.fields ?? {})} ${record.error ? JSON.stringify(record.error) : ""}`); if (record.event === (process.env.EVENT ?? "text model loaded") && ++n === 1) loaded.resolve(); }, cannotOpen: () => {}, captureFailed: () => {}, shellThumbnail: () => null }); break; }
    catch (e) { last = e; s.destroy(); if (Date.now() - t0 > 15000) throw new Error("no service " + err + last); await sleep(30); } }
  await Promise.race([loaded.promise, sleep(20000)]);
  await sleep(delay);
  const t1 = Date.now(); void peer.call("stop").catch(() => {});
  await peer.closed; const took = Date.now() - t1; const [code, sig] = await gone;
  const all = logs.join("\n"); const died = /worker process stopped (.*)/.exec(all)?.[1]; const closed = all.includes("library process closed");
  rmSync(lib, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 });
  return { delay, died, closed, code, sig, took, logs, err };
}
const out: any[] = []; let next = 0;
await Promise.all(Array.from({ length: Number(par) }, async () => { while (next < Number(runs)) { const i = next++; out.push(await run(i)); } }));
const bad = out.filter((r) => r.died || !r.closed || r.code !== 0);
console.log(`runs=${out.length} workerCrashed=${out.filter((r) => r.died).length} notClosed=${out.filter((r) => !r.closed).length} serviceBadExit=${out.filter((r) => r.code !== 0).length}`);
for (const d of ds) { const at = out.filter((r) => r.delay === d); console.log(`  delay ${d}: ${at.filter((r) => r.died).length}/${at.length} crashed, max stop ${Math.max(...at.map((r) => r.took))}ms`); }
if (bad[0]) console.log("FIRST BAD", JSON.stringify({ ...bad[0], logs: undefined }), "\n" + bad[0].logs.join("\n"));
if (process.env.SHOW) console.log(out[0].logs.join("\n"));
