import { spawn, spawnSync, type ChildProcessWithoutNullStreams } from "node:child_process";
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  readFileSync,
  statSync,
  unlinkSync,
  writeFileSync,
} from "node:fs";
import path from "node:path";

type JsonObject = Record<string, unknown>;
type BatchStep = { tool: string; arguments: JsonObject };
type Batch = { name?: string; session?: JsonObject; steps: BatchStep[] };
type StepResult = {
  tool: string;
  arguments: JsonObject;
  ok: boolean;
  text?: string;
  error?: string;
};

const root = path.resolve(import.meta.dir, "../../../..");
const defaultAppBin = targetFile("inkling-app");

// Narrows unknown JSON input to a plain object before property access.
function isRecord(value: unknown): value is JsonObject {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

// Formats unknown thrown values for one-line command failures.
function errorMessage(error: unknown) {
  return error instanceof Error ? error.message : String(error);
}

// Validates one batch step at the JSON boundary before it reaches MCP.
function parseStep(value: unknown, index: number): BatchStep {
  if (!isRecord(value) || typeof value.tool !== "string" || value.tool.length === 0) {
    throw new Error(`step ${index + 1} needs a non-empty string tool`);
  }
  const args = "arguments" in value ? value.arguments : {};
  if (!isRecord(args)) throw new Error(`step ${index + 1} arguments must be an object`);
  return { tool: value.tool, arguments: args };
}

// Parses and validates the batch file the runner executes.
function parseBatch(file: string): Batch {
  const parsed: unknown = JSON.parse(readFileSync(file, "utf8"));
  if (!isRecord(parsed)) throw new Error(`${file} must contain a JSON object`);
  if (!Array.isArray(parsed.steps) || parsed.steps.length === 0)
    throw new Error(`${file} needs a non-empty steps array`);
  const batch: Batch = { steps: parsed.steps.map(parseStep) };
  if (typeof parsed.name === "string") batch.name = parsed.name;
  if (isRecord(parsed.session)) batch.session = parsed.session;
  return batch;
}

// Writes the latest evidence JSON where a partial run can inspect it.
function writeJson(file: string, value: unknown) {
  mkdirSync(path.dirname(file), { recursive: true });
  writeFileSync(file, `${JSON.stringify(value, null, 2)}\n`);
}

// Removes a CLI flag and its value before positional arguments are interpreted.
function takeFlagValue(args: string[], flag: string, fallback: string) {
  const at = args.indexOf(flag);
  if (at < 0) return fallback;
  const value = args[at + 1];
  args.splice(at, value === undefined ? 1 : 2);
  return value ?? fallback;
}

// Resolves a Cargo target binary while honoring CARGO_TARGET_DIR as Cargo does from the repo root.
function targetFile(name: string) {
  const configured = process.env.CARGO_TARGET_DIR ?? path.join(root, "target");
  const targetDir = path.isAbsolute(configured) ? configured : path.resolve(root, configured);
  const file = process.platform === "win32" ? `${name}.exe` : name;
  return path.join(targetDir, "debug", file);
}

// Chooses the requested Rust toolchain, or the installed Windows GNU toolchain required on this machine.
function qaToolchain() {
  if (process.env.INKLING_QA_TOOLCHAIN) {
    const override = process.env.INKLING_QA_TOOLCHAIN.replace(/^\+/u, "");
    if (process.platform === "win32" && override.includes("msvc")) {
      throw new Error(
        "INKLING_QA_TOOLCHAIN must not select MSVC on this machine; use an x86_64-pc-windows-gnu toolchain",
      );
    }
    return override;
  }
  if (process.platform !== "win32") return undefined;
  const listed = spawnSync("rustup", ["toolchain", "list"], {
    encoding: "utf8",
    windowsHide: true,
  });
  if (listed.status === 0) {
    for (const candidate of ["1.101.0-x86_64-pc-windows-gnu", "stable-x86_64-pc-windows-gnu"]) {
      if (listed.stdout.includes(candidate)) return candidate;
    }
  }
  throw new Error(
    "no x86_64-pc-windows-gnu Rust toolchain is installed; install or select one without using MSVC",
  );
}

// Converts the chosen rustup toolchain into Cargo command-line form.
function cargoPrefix() {
  const toolchain = qaToolchain();
  return toolchain ? [`+${toolchain}`] : [];
}

// Supplies the dynamic ONNX Runtime path needed by GNU Windows builds.
function onnxRuntimeEnv(env: NodeJS.ProcessEnv) {
  if (process.platform !== "win32") return env;
  const configured = process.env.ORT_LIB_LOCATION ?? process.env.ORT_LIB_PATH;
  const local = path.join(
    process.env.USERPROFILE ?? "",
    "Important",
    "projects",
    "scratch",
    "onnxruntime-1.31.0",
    "onnxruntime-win-x64-1.31.0",
    "lib",
  );
  const onnxLib =
    configured ?? (existsSync(path.join(local, "onnxruntime.dll")) ? local : undefined);
  if (!onnxLib) return env;
  return {
    ...env,
    ORT_LIB_LOCATION: onnxLib,
    ORT_PREFER_DYNAMIC_LINK: process.env.ORT_PREFER_DYNAMIC_LINK ?? "1",
    PATH: `${onnxLib}${path.delimiter}${process.env.PATH ?? ""}`,
  };
}

// Builds inkling-qa with the local toolchain and dependency environment.
function runCargoBuild() {
  const extra = (process.env.INKLING_QA_CARGO_ARGS ?? "").split(/\s+/).filter(Boolean);
  const ignoreRustVersion =
    qaToolchain() === "stable-x86_64-pc-windows-gnu" && !extra.includes("--ignore-rust-version")
      ? ["--ignore-rust-version"]
      : [];
  const args = [...cargoPrefix(), "build", ...extra, ...ignoreRustVersion, "-p", "inkling-qa"];
  return new Promise<void>((resolve, reject) => {
    const child = spawn("cargo", args, {
      cwd: root,
      env: onnxRuntimeEnv(process.env),
      stdio: ["ignore", "inherit", "pipe"],
      windowsHide: true,
    });
    let stderr = "";
    child.stderr.on("data", (chunk: string) => {
      stderr = `${stderr}${chunk}`.slice(-8000);
      process.stderr.write(chunk);
    });
    child.on("error", reject);
    child.on("exit", (code, signal) => {
      if (code === 0) resolve();
      else
        reject(
          new Error(`cargo build -p inkling-qa exited (${code ?? signal ?? "unknown"}): ${stderr}`),
        );
    });
  });
}

// Replaces an oversized GNU debug binary with a stripped copy Windows can load.
function stripLargeWindowsBinary(file: string) {
  if (
    process.platform !== "win32" ||
    !existsSync(file) ||
    statSync(file).size < 512 * 1024 * 1024
  ) {
    return;
  }
  const stripped = `${file}.verify-stripped`;
  const strip = spawnSync("strip", [file, "-o", stripped], {
    encoding: "utf8",
    windowsHide: true,
  });
  if (strip.status !== 0) {
    throw new Error(
      `${path.basename(file)} is ${statSync(file).size} bytes and Windows cannot load unstripped GNU debug binaries; install GNU strip or set INKLING_QA_TOOLCHAIN: ${strip.stderr}`,
    );
  }
  copyFileSync(stripped, file);
  unlinkSync(stripped);
}

// Builds and repairs the QA executable before it is used as an MCP server.
async function ensureQaBinary() {
  await runCargoBuild();
  const binary = targetFile("inkling-qa");
  stripLargeWindowsBinary(binary);
  return binary;
}

// Validates the per-request timeout supplied through the environment.
function requestTimeoutMs() {
  const raw = process.env.INKLING_QA_TIMEOUT_MS;
  if (raw === undefined) return 300_000;
  const timeout = Number(raw);
  if (!Number.isFinite(timeout) || timeout <= 0) {
    throw new Error("INKLING_QA_TIMEOUT_MS must be a positive number of milliseconds");
  }
  return Math.floor(timeout);
}

// Owns one line-delimited MCP stdio child and matches responses to requests.
class McpClient {
  private child: ChildProcessWithoutNullStreams;
  private buffer = "";
  private nextId = 1;
  private stderr = "";
  private pending = new Map<
    number,
    { resolve: (value: JsonObject) => void; reject: (error: Error) => void }
  >();

  private constructor(qaBin: string, appBin: string) {
    this.child = spawn(qaBin, ["mcp", "--app-bin", appBin], {
      cwd: root,
      env: onnxRuntimeEnv(process.env),
      stdio: ["pipe", "pipe", "pipe"],
      windowsHide: true,
    });
    this.child.stdout.setEncoding("utf8");
    this.child.stderr.setEncoding("utf8");
    this.child.stdout.on("data", (chunk: string) => this.accept(chunk));
    this.child.stderr.on("data", (chunk: string) => {
      this.stderr = `${this.stderr}${chunk}`.slice(-8000);
    });
    this.child.stdin.on("error", (error) => this.failAll(error));
    this.child.on("error", (error) => this.failAll(error));
    this.child.on("exit", (code, signal) => {
      this.failAll(
        new Error(
          `inkling-qa mcp exited (${code ?? signal ?? "unknown"}): ${this.stderr.slice(-2000)}`,
        ),
      );
    });
  }

  // Builds the harness, repairs the default app snapshot binary, and initializes MCP.
  static async start(appBin: string) {
    const qaBin = await ensureQaBinary();
    if (path.resolve(appBin) === path.resolve(targetFile("inkling-app"))) {
      stripLargeWindowsBinary(appBin);
    }
    const client = new McpClient(qaBin, appBin);
    try {
      await client.initialize();
      return client;
    } catch (error) {
      await client.close();
      throw error;
    }
  }

  // Fails every outstanding request when the MCP child exits or cannot start.
  private failAll(error: Error) {
    for (const pending of this.pending.values()) pending.reject(error);
    this.pending.clear();
  }

  // Decodes complete newline-delimited JSON-RPC responses from the child.
  private accept(chunk: string) {
    this.buffer += chunk;
    for (;;) {
      const end = this.buffer.indexOf("\n");
      if (end < 0) return;
      const line = this.buffer.slice(0, end).trim();
      this.buffer = this.buffer.slice(end + 1);
      if (!line) continue;
      let message: unknown;
      try {
        message = JSON.parse(line);
      } catch {
        continue;
      }
      if (!isRecord(message) || typeof message.id !== "number") continue;
      const pending = this.pending.get(message.id);
      if (!pending) continue;
      this.pending.delete(message.id);
      if ("error" in message) {
        pending.reject(new Error(`MCP error: ${JSON.stringify(message.error)}`));
      } else {
        pending.resolve(isRecord(message.result) ? message.result : {});
      }
    }
  }

  // Sends one JSON-RPC request and bounds how long its response may take.
  private request(method: string, params: JsonObject) {
    const id = this.nextId;
    this.nextId += 1;
    const timeoutMs = requestTimeoutMs();
    return new Promise<JsonObject>((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`${method} timed out after ${timeoutMs} ms`));
      }, timeoutMs);
      this.pending.set(id, {
        resolve: (value) => {
          clearTimeout(timer);
          resolve(value);
        },
        reject: (error) => {
          clearTimeout(timer);
          reject(error);
        },
      });
      this.child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`);
    });
  }

  // Performs the MCP handshake required before tool calls.
  private async initialize() {
    await this.request("initialize", {
      protocolVersion: "2024-11-05",
      capabilities: {},
      clientInfo: { name: "verify-inkling", version: "1.0.0" },
    });
    this.child.stdin.write(
      `${JSON.stringify({ jsonrpc: "2.0", method: "notifications/initialized", params: {} })}\n`,
    );
  }

  // Calls one MCP tool and converts its text content or error into runner terms.
  async callTool(tool: string, args: JsonObject) {
    const result = await this.request("tools/call", { name: tool, arguments: args });
    const content = result.content;
    const text = Array.isArray(content)
      ? content
          .flatMap((part) =>
            isRecord(part) && part.type === "text" && typeof part.text === "string"
              ? [part.text]
              : [],
          )
          .join("\n")
      : JSON.stringify(result);
    if (result.isError === true) throw new Error(text || `${tool} failed`);
    return { raw: result, text };
  }

  // Closes stdin so the MCP server can drop its SQLite fixture, then kills only a stuck child.
  async close() {
    try {
      this.child.stdin.end();
    } catch {}
    if (this.child.exitCode !== null || this.child.killed) return;
    const exited = new Promise<boolean>((resolve) => {
      this.child.once("exit", () => resolve(true));
      setTimeout(() => resolve(false), 2_000).unref();
    });
    if (!(await exited) && !this.child.killed) this.child.kill();
  }
}

// Runs steps in order, writing partial evidence after every result.
async function executeSteps(client: McpClient, steps: BatchStep[], outFile: string) {
  const results: StepResult[] = [];
  const write = () => writeJson(outFile, { root, results });
  write();
  for (const step of steps) {
    const result: StepResult = { tool: step.tool, arguments: step.arguments, ok: false };
    try {
      const answer = await client.callTool(step.tool, step.arguments);
      result.ok = true;
      result.text = answer.text;
    } catch (error) {
      result.error = errorMessage(error);
    }
    results.push(result);
    write();
    if (!result.ok) return false;
  }
  return true;
}

// Prints the runner contract agents can rely on without reading the implementation.
function usage() {
  console.log(`verify-inkling qa harness

Usage:
  bun .claude/skills/verify-inkling/scripts/qa.ts doctor [evidence-dir] [--app-bin <path>]
  bun .claude/skills/verify-inkling/scripts/qa.ts run <steps.json> [results.json] [--app-bin <path>]

Batch format:
  {"session":{"fixture":"demo","width":1440,"height":900},"steps":[{"tool":"qa_inspect_state","arguments":{}}]}

Environment:
  INKLING_QA_TOOLCHAIN   rustup toolchain override; Windows picks an installed GNU toolchain
  INKLING_QA_CARGO_ARGS  extra cargo build arguments, space-separated
  INKLING_QA_TIMEOUT_MS  per-call timeout, default 300000

Windows notes:
  The runner uses an installed x86_64-pc-windows-gnu toolchain when present, never the repo's
  MSVC host fallback. It uses ORT_LIB_LOCATION/ORT_LIB_PATH when set, or the local ONNX Runtime
  1.31.0 scratch copy when present. Very large GNU debug executables are stripped in target/ so
  Windows can load them.
`);
}

// Parses the command, runs doctor or one batch, and preserves exit status.
async function main() {
  const args = process.argv.slice(2);
  const command = args.shift();
  const appBin = path.resolve(takeFlagValue(args, "--app-bin", defaultAppBin));
  if (!command || command === "help" || command === "--help" || command === "-h") {
    usage();
    return;
  }
  if (command === "doctor") {
    const evidenceDir = path.resolve(
      args[0] ?? path.join(root, ".artifacts", "verify-inkling", "doctor"),
    );
    mkdirSync(evidenceDir, { recursive: true });
    const png = path.join(evidenceDir, "doctor.png");
    const out = path.join(evidenceDir, "doctor-results.json");
    const client = await McpClient.start(appBin);
    try {
      const ok = await executeSteps(
        client,
        [
          { tool: "qa_start_session", arguments: { fixture: "demo", width: 1440, height: 900 } },
          { tool: "qa_inspect_state", arguments: {} },
          { tool: "qa_audit", arguments: {} },
          { tool: "qa_snapshot_png", arguments: { png_path: png } },
        ],
        out,
      );
      if (!ok || !existsSync(png)) throw new Error(`doctor failed; read ${out}`);
      console.log(JSON.stringify({ ok: true, evidenceDir, results: out, png }));
    } finally {
      await client.close();
    }
    return;
  }
  if (command === "run") {
    const batchFile = args[0];
    if (!batchFile) throw new Error("run needs a steps.json path");
    const batchPath = path.resolve(batchFile);
    const batch = parseBatch(batchPath);
    const defaultOut = batchPath.endsWith(".steps.json")
      ? batchPath.replace(/\.steps\.json$/u, ".results.json")
      : `${batchPath}.results.json`;
    const out = path.resolve(args[1] ?? defaultOut);
    const steps = batch.session
      ? [{ tool: "qa_start_session", arguments: batch.session }, ...batch.steps]
      : batch.steps;
    if (steps[0]?.tool !== "qa_start_session") {
      throw new Error("a batch must start a session, either with session or qa_start_session");
    }
    const client = await McpClient.start(appBin);
    try {
      const ok = await executeSteps(client, steps, out);
      console.log(JSON.stringify({ ok, results: out }));
      if (!ok) process.exitCode = 1;
    } finally {
      await client.close();
    }
    return;
  }
  throw new Error(`unknown command ${command}`);
}

main().catch((error) => {
  console.error(`verify-inkling qa: ${errorMessage(error)}`);
  process.exitCode = 1;
});
