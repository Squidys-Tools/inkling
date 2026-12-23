// Scratch probe (not for merge): launches the packaged app several times on one library and
// prints where each launch's page-load time goes, from the page's own timing entries.
import { mkdtemp, readFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { connect, pageTarget } from "./cdp.ts";

const executable = process.argv[2]!;
const launches = Number(process.argv[3] ?? 4);
const dataDirectory = await mkdtemp(join(tmpdir(), "inkling-probe-"));
const readLog = () => readFile(join(dataDirectory, "logs", "inkling.log"), "utf8").catch(() => "");

for (let run = 1; run <= launches; run++) {
  const port = 9300 + Math.floor(Math.random() * 500);
  const before = (await readLog()).length;
  const spawned = Date.now();
  const app = Bun.spawn(
    [
      executable,
      `--user-data-dir=${dataDirectory}`,
      `--remote-debugging-port=${port}`,
      ...(process.platform === "linux" ? ["--no-sandbox"] : []),
    ],
    { stdout: "ignore", stderr: "ignore" },
  );
  try {
    const page = await connect(await pageTarget(port, 60_000, 5));
    const deadline = Date.now() + 30_000;
    while (
      !(await page
        .evaluate<boolean>(
          `document.visibilityState === "visible" && document.readyState === "complete" && document.body.innerText.length > 20`,
        )
        .catch(() => false))
    ) {
      if (Date.now() > deadline) throw new Error("never showed");
      await Bun.sleep(50);
    }
    await Bun.sleep(3000);
    const timing = await page.evaluate<string>(`(() => {
      const n = performance.getEntriesByType("navigation")[0];
      const o = performance.timeOrigin;
      const r = (v) => Math.round(v);
      const lines = [
        "timeOrigin since spawn: " + r(o - ${spawned}),
        "nav: fetchStart " + r(n.fetchStart) + " responseStart " + r(n.responseStart) + " responseEnd " + r(n.responseEnd) +
          " domInteractive " + r(n.domInteractive) + " DCL " + r(n.domContentLoadedEventStart) + "-" + r(n.domContentLoadedEventEnd) +
          " load " + r(n.loadEventEnd),
      ];
      for (const e of performance.getEntriesByType("resource").slice(0, 40))
        lines.push("res " + e.name.replace(location.origin, "") + " start " + r(e.startTime) + " dur " + r(e.duration) +
          " resp " + r(e.responseStart) + "-" + r(e.responseEnd) + " size " + e.encodedBodySize + " type " + e.initiatorType);
      const paint = performance.getEntriesByType("paint").map((p) => p.name + " " + r(p.startTime)).join(", ");
      lines.push("paint: " + paint);
      return lines.join("\\n");
    })()`);
    page.close();
    const log = (await readLog()).slice(before);
    console.log(`\n===== launch ${run} =====`);
    console.log(log.split("\n").filter((l) => / at=|took=/.test(l)).map((l) => l.slice(24)).join("\n"));
    console.log(timing);
  } finally {
    app.kill();
    await app.exited;
    await Bun.sleep(4000);
  }
}
