import { randomBytes, randomUUID } from "node:crypto";
import { readFile, rename, rm, writeFile } from "node:fs/promises";
import type { Server } from "node:net";
import { resolve } from "node:path";
import { parseArgs } from "node:util";
import { createRelay, hashToken, type RelayConfig } from "./relay.ts";

// `bun run relay -- serve|add|remove ...`: see docs/operations/self-hosting.md.
const { values, positionals } = parseArgs({
  allowPositionals: true,
  options: {
    config: { type: "string" },
    host: { type: "string", default: "0.0.0.0" },
    "public-port": { type: "string", default: "443" },
    "control-port": { type: "string", default: "8080" },
  },
});

const fail = (message: string): never => {
  console.error(message);
  process.exit(1);
};
const configPath = resolve(values.config ?? fail("--config is required"));
const [command, hostname] = positionals;

const loadConfig = async (): Promise<RelayConfig> => {
  try {
    const { libraries } = JSON.parse(await readFile(configPath, "utf8")) as Partial<RelayConfig>;
    return { libraries: libraries ?? {} };
  } catch (cause) {
    if ((cause as NodeJS.ErrnoException).code === "ENOENT") return { libraries: {} };
    throw cause;
  }
};
const saveConfig = async (config: RelayConfig) => {
  const temporary = `${configPath}.${randomUUID()}.tmp`;
  try {
    await writeFile(temporary, `${JSON.stringify(config, null, 2)}\n`, { flag: "wx", mode: 0o600 });
    await rename(temporary, configPath);
  } finally {
    await rm(temporary, { force: true }).catch(() => {});
  }
};
const port = (name: "public-port" | "control-port") => {
  const value = values[name];
  if (!/^\d+$/.test(value) || Number(value) > 65535) fail(`--${name} must be a port number`);
  return Number(value);
};

if (command === "add" || command === "remove") {
  const name = hostname?.toLowerCase() ?? fail(`${command} needs a hostname`);
  if (!/^[a-z0-9.-]+$/.test(name)) fail(`${hostname} is not a hostname`);
  const config = await loadConfig();
  if (command === "remove") {
    delete config.libraries[name];
    await saveConfig(config);
    console.log(`${name} removed. Its tunnel closes at its next connection.`);
  } else {
    const token = randomBytes(32).toString("base64url");
    config.libraries[name] = hashToken(token);
    await saveConfig(config);
    console.log(`${name} added. Give its library this token; it is not shown again:`);
    console.log(`  ${token}`);
  }
} else if (command === "serve") {
  const relay = createRelay({ loadConfig });
  const publicPort = port("public-port");
  const controlPort = port("control-port");
  const refused = (cause: Error) => fail(`inkling relay could not start: ${cause.message}`);
  const listen = (server: Server, port: number) =>
    new Promise<void>((resolve) => {
      server.once("error", refused).listen(port, values.host, () => {
        // Once listening, an accept error such as EMFILE is no reason to stop the relay.
        server.off("error", refused).on("error", (cause) => console.error(cause));
        resolve();
      });
    });
  await Promise.all([listen(relay.publicServer, publicPort), listen(relay.control, controlPort)]);
  console.log(
    `inkling relay: browsers on ${values.host}:${publicPort}, libraries on ${values.host}:${controlPort}`,
  );
  const stop = () => void relay.close().then(() => process.exit(0));
  process.once("SIGINT", stop);
  process.once("SIGTERM", stop);
} else {
  fail("usage: relay serve|add <hostname>|remove <hostname> --config <file>");
}
