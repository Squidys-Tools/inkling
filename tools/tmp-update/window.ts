import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { connect } from "../smoke/cdp.ts";
const [setup] = process.argv.slice(2) as [string];
const LOG = join(process.env.TEMP!, "inkling-setup.log");
let port = 9500;
async function run(label: string) {
  port++;
  const dev = join(process.env.TEMP!, `dev-${port}`); await Bun.$`mkdir -p ${dev}`.quiet();
  await Bun.$`reg add HKLM\\SOFTWARE\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments /v setup.exe /t REG_SZ /d ${`--remote-debugging-port=${port} --remote-allow-origins=*`} /f`.nothrow();
  await Bun.$`cmd /c rmdir /s /q ${join(process.env.TEMP!, "inkling-setup-webview")}`.nothrow().quiet();
  const p = Bun.spawn([setup], { env: { ...process.env, INKLING_SETUP_DEV: dev } });
  let target: any; for (let i = 0; i < 200 && !target; i++) { await Bun.sleep(100); target = await fetch(`http://127.0.0.1:${port}/json/list`).then((r) => r.json()).then((l: any) => l.find((t: any) => t.type === "page")).catch(() => undefined); }
  if (!target) { console.log(label, "no window page", p.exitCode, existsSync(LOG) ? readFileSync(LOG, "utf8") : "no log"); console.log(await Bun.$`powershell -NoProfile -Command "Get-Process *webview*,inkling* | select Name,Id,MainWindowTitle | ft; Get-ItemProperty 'HKLM:\\SOFTWARE\\WOW6432Node\\Microsoft\\EdgeUpdate\\Clients\\*' | select name,pv | ft; Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | select -First 1 CommandLine | fl"`.nothrow().text()); p.kill(); process.exitCode = 1; return; }
  const page = await connect(target); await Bun.sleep(1000);
  const t = performance.now(); await page.evaluate(`document.getElementById("install").click()`);
  let text = "";
  while (performance.now() - t < 90_000) { text = await page.evaluate<string>(`document.body.innerText`).catch(() => "closed"); if (/all set|didn.t finish|closed/i.test(text)) break; await Bun.sleep(50); }
  console.log(label, ((performance.now() - t) / 1000).toFixed(1), "s:", text.replaceAll("\n", " | "));
  const log = join(dev, "progress.log"); if (existsSync(log)) console.log(readFileSync(log, "utf8").split("\n").filter((_, i, a) => i % 5 === 0 || i > a.length - 4).join("\n"));
  await Promise.race([p.exited, Bun.sleep(8000)]); p.kill();
  console.log(readFileSync(LOG, "utf8"));
}
await run("first install"); await run("again");
