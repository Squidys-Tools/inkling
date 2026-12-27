import { readFileSync } from "node:fs";
import { join } from "node:path";
import WebSocket from "ws";
import { pickRun, runStates } from "./clean-dev.ts";
const run = pickRun(runStates(), process.env.INKLING_RUN);
const settings = JSON.parse(readFileSync(join(run.library, "web-access.json"), "utf8"));
const origin = `http://127.0.0.1:${settings.port}`;
const out: Record<string, unknown> = { originReachable: true };
const sessionAnon = await fetch(`${origin}/api/session`, { cache: "no-store" });
out.anonSession = sessionAnon.status;
const pairNoOrigin = await fetch(`${origin}/api/pair`, {
  method: "POST",
  headers: { "Content-Type": "application/json" },
  body: JSON.stringify({ token: settings.token }),
});
out.pairWithoutOrigin = pairNoOrigin.status;
const paired = await fetch(`${origin}/api/pair`, {
  method: "POST",
  headers: { "Content-Type": "application/json", Origin: origin },
  body: JSON.stringify({ token: settings.token }),
});
out.pairWithOrigin = paired.status;
const cookie = paired.headers.get("set-cookie")?.split(";")[0] ?? "";
const session = await fetch(`${origin}/api/session`, {
  headers: { Cookie: cookie },
  cache: "no-store",
});
out.pairedSession = session.status;
const page = await fetch(`${origin}/`, { headers: { Cookie: cookie } });
out.page = page.status;
out.pageHasRoot = (await page.text()).includes('id="root"');
const badAsset = await fetch(`${origin}/library-assets/items/none`);
out.unpairedAsset = badAsset.status;
out.websocket = await new Promise((resolve) => {
  const ws = new WebSocket(`${origin.replace("http", "ws")}/rpc`, {
    headers: { Cookie: cookie, Origin: origin },
  });
  const timer = setTimeout(() => {
    ws.terminate();
    resolve("timeout");
  }, 5000);
  ws.once("open", () => {
    clearTimeout(timer);
    ws.close();
    resolve("open");
  });
  ws.once("error", (error) => {
    clearTimeout(timer);
    resolve(`error:${error.message.slice(0, 60)}`);
  });
});
console.log(JSON.stringify(out, null, 2));
