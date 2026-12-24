// Keep running: host leaves, service stays and recycles its idle worker, host returns, then quits. usage: keep.ts <exe> <service.mjs>
import { mkdtempSync, rmSync, readFileSync } from "node:fs"; import { spawn } from "node:child_process"; import { createConnection } from "node:net"; import { once } from "node:events"; import { tmpdir } from "node:os"; import { join } from "node:path";
const { createPeer } = await import("../../packages/rpc-electron/src/peer.ts"); const { socketPort } = await import("../../packages/rpc-electron/src/socket-port.ts");
const { greetService } = await import("../../apps/desktop/src/service/handshake.ts"); const { serviceAddress, serviceToken, prepareSocketDirectory } = await import("../../apps/desktop/src/service/address.ts");
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms)); const [exe, script] = process.argv.slice(2);
const lib = mkdtempSync(join(tmpdir(), "ik-")); const address = serviceAddress(lib); const token = await serviceToken(lib); await prepareSocketDirectory(address, lib);
const child = spawn(exe, [script, "--library-directory", lib, "--app-version", "0.1.0", "--build", "x", "--pictures-directory", lib, "--app-executable", process.execPath, "--packaged"], { cwd: lib, stdio: "ignore", env: { ...process.env, ELECTRON_RUN_AS_NODE: "1" } });
const gone = once(child, "exit"); const lines: string[] = [];
const dial = async () => { for (;;) { const s = createConnection(address); try { await once(s, "connect"); const p = socketPort(s); await greetService(p, token, "host"); return createPeer(p, { log: ({ source, record }: any) => { lines.push(`${source} ${record.event} ${JSON.stringify(record.fields ?? {})}`); }, cannotOpen() {}, captureFailed() {}, shellThumbnail: () => null }); } catch { s.destroy(); await sleep(50); } } };
let peer = await dial(); await peer.call("setKeepRunning", true); while (!lines.some((l) => l.includes("text model loaded"))) await sleep(50);
peer.close(); await sleep(15000); console.log("still running without the app:", child.exitCode === null);
await sleep(Number(process.env.IDLE ?? 70000));
peer = await dial(); console.log("reached again"); void peer.call("stop").catch(() => {}); await peer.closed; console.log("service exit", await gone);
console.log(readFileSync(join(lib, "logs/inkling.log"), "utf8")); console.log("-- while connected\n" + lines.join("\n")); rmSync(lib, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 });
