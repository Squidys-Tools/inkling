const BINARY_ARTIFACT = /(?:\.(?:db|sqlite3?|onnx|safetensors|gguf)|-(?:wal|shm))$/i;
const ALLOWED_BENCHMARK_RESULTS = new Set([
  "benchmarks/results/results-latest.json",
  "benchmarks/results/summary.md",
]);
const USER_PATH_SCAN =
  /\.(?:[cm]?[jt]sx?|jsonc?|lock|ya?ml|toml|md|html|css|py|ps1|rs|nsh|manifest|rc|patch)$/i;
const TEST_FILE = /\.test\.tsx?$/i;
const LOCALHOST_PORT = /\b(?:localhost|127\.0\.0\.1):\d{2,5}\b/i;
const USER_PATH = /(?:^|[^\w.+:-])((?:c:[\\/]+users[\\/]+|\/users\/|\/home\/)[\w.-]+)/i;

export type TrackedFileViolation =
  | { file: string; rule: "binary-artifact" | "benchmark-result" }
  | { file: string; rule: "user-path" | "localhost-port"; line: number; match: string };

export const scansUserPaths = (file: string) => {
  const name = file.slice(file.lastIndexOf("/") + 1);
  return (
    file !== "docs/changelog.md" &&
    !TEST_FILE.test(file) &&
    (USER_PATH_SCAN.test(file) || name.startsWith("."))
  );
};

export function findTrackedFileViolations(files: string[], read: (path: string) => string) {
  const findings: TrackedFileViolation[] = [];
  for (const name of files) {
    const file = name.replaceAll("\\", "/");
    if (BINARY_ARTIFACT.test(file)) findings.push({ file, rule: "binary-artifact" });
    if (file.startsWith("benchmarks/results/") && !ALLOWED_BENCHMARK_RESULTS.has(file)) {
      findings.push({ file, rule: "benchmark-result" });
    }
    if (!scansUserPaths(file)) continue;
    read(file)
      .split("\n")
      .forEach((line, index) => {
        const match = USER_PATH.exec(line);
        if (match) {
          findings.push({ file, rule: "user-path", line: index + 1, match: match[1]! });
        }
        const port = LOCALHOST_PORT.exec(line);
        if (port) findings.push({ file, rule: "localhost-port", line: index + 1, match: port[0] });
      });
  }
  return findings;
}
