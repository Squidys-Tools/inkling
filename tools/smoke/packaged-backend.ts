import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { mkdtemp, readFile, readdir, rm, writeFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath, pathToFileURL } from "node:url";
import { Worker } from "node:worker_threads";
import { modelRuntime } from "../../apps/desktop/src/rust-service.ts";

// Runs the packaged app's own PDF chunk, OCR worker, sharp and ONNX models on its
// Electron Node runtime, with no window and no library. Default: the `bun run dist` output.
const root = resolve(import.meta.dirname, "../..");
const mac = process.platform === "darwin";
const windows = process.platform === "win32";
const appDirectory = resolve(
  process.argv[2] ??
    join(
      root,
      ".artifacts/electron",
      mac ? "mac-arm64" : windows ? "win-unpacked" : "linux-unpacked",
    ),
);
const contents = mac ? join(appDirectory, "inkling.app/Contents") : appDirectory;
const resources = join(contents, mac ? "Resources" : "resources");

if (!process.versions.electron) {
  const result = spawnSync(
    join(contents, mac ? "MacOS/inkling" : windows ? "inkling.exe" : "inkling"),
    [fileURLToPath(import.meta.url), appDirectory],
    {
      env: { ...process.env, ELECTRON_RUN_AS_NODE: "1" },
      stdio: "inherit",
    },
  );
  if (result.error) throw result.error;
  assert.equal(
    result.status,
    0,
    `packaged backend exited ${result.status}, signal ${result.signal}`,
  );
} else {
  // Node-only native/module checks: no renderer, user library or sandbox override.
  const archive = join(resources, "app.asar");
  const unpacked = join(resources, "app.asar.unpacked");
  const require = createRequire(join(archive, "package.json"));
  const scratch = await mkdtemp(join(tmpdir(), "inkling-backend-smoke-"));
  const originalFontScan = process.env.DISABLE_SYSTEM_FONTS_LOAD;
  let worker: import("tesseract.js").Worker | undefined;
  let inference: import("onnxruntime-node").InferenceSession | undefined;
  try {
    // electron-builder 26 packs the whole repository when a files list holds only exclusions.
    assert.deepEqual(
      (await readdir(archive)).sort(),
      ["dist", "node_modules", "package.json"],
      "the archive holds only the build, its runtime dependencies and package.json",
    );
    assert.deepEqual((await readdir(join(archive, "dist"))).sort(), [
      "desktop",
      "page-reader",
      "renderer",
    ]);
    const modules = await readdir(join(archive, "node_modules"));
    assert(
      !modules.includes("effect") && !modules.includes("@effect"),
      "Effect is bundled, not shipped in node_modules",
    );
    const chunks = join(archive, "dist/desktop");
    const pdfChunk = (await readdir(chunks)).find((name) => /^worker-pdf-.*\.mjs$/.test(name));
    assert(pdfChunk, "the worker's packaged PDF chunk is present");
    const pdf: typeof import("../../packages/jobs/src/pdf.ts") = await import(
      pathToFileURL(join(chunks, pdfChunk)).href
    );
    const fixtures = join(root, "packages/jobs/src/fixtures");
    const native = await pdf.extractPdfTextByPages(
      await readFile(join(fixtures, "pdf-native-text-01.pdf")),
    );
    assert.match(native.text.toLowerCase(), /local first/);
    const thumbnail = await pdf.renderPdfFirstPage(
      await readFile(join(fixtures, "pdf-native-text-01.pdf")),
    );
    assert.equal(thumbnail.subarray(1, 4).toString(), "PNG");
    assert.equal(
      process.env.DISABLE_SYSTEM_FONTS_LOAD,
      originalFontScan,
      "font-scan setting does not leak",
    );
    console.log("PASS packaged PDF worker, fonts and raster thumbnail");

    const { createWorker }: typeof import("tesseract.js") = require("tesseract.js");
    const tesseractDirectory = dirname(require.resolve("tesseract.js").replace(archive, unpacked));
    const languageDirectory = dirname(
      require.resolve("@tesseract.js-data/eng").replace(archive, unpacked),
    );
    worker = await createWorker("eng", 1, {
      cachePath: scratch,
      langPath: join(languageDirectory, "4.0.0_best_int"),
      workerPath: join(tesseractDirectory, "worker-script/node/index.js"),
      gzip: true,
    });
    const image = await worker.recognize(await readFile(join(fixtures, "image-columns-01.png")));
    assert.match(image.data.text.toLowerCase(), /field notes/);
    const scanned = await pdf.extractPdfTextByPages(
      await readFile(join(fixtures, "pdf-scanned-01.pdf")),
      {
        recognize: async (bytes) => (await worker!.recognize(bytes)).data.text,
      },
    );
    assert.equal(scanned.ocrPages, 1);
    assert.match(scanned.text.toLowerCase(), /memorandum/);
    console.log("PASS packaged English OCR worker and scanned PDF OCR");

    const sharp: typeof import("sharp").default = require("sharp");
    const sharpEsm: typeof import("sharp").default = (
      await import(pathToFileURL(require.resolve("sharp").replace(/index\.cjs$/, "index.mjs")).href)
    ).default;
    for (const backend of [sharp, sharpEsm]) {
      assert.equal(
        Boolean((backend.versions as Record<string, string | undefined>).emscripten),
        process.platform === "linux",
        "only Linux Electron selects the WASM backend",
      );
      const webp = await backend(thumbnail).resize(128, 128).webp().toBuffer();
      assert.equal((await backend(webp).metadata()).width, 128);
    }
    console.log("PASS packaged sharp CJS/ESM resize and WebP decode");

    const ort: typeof import("onnxruntime-node") = require("onnxruntime-node");
    const manifest = JSON.parse(
      await readFile(join(root, "packages/jobs/src/model-manifest.json"), "utf8"),
    );
    const modelRoot = join(resources, "models");
    const { Tokenizer }: typeof import("@huggingface/tokenizers") = await import(
      pathToFileURL(require.resolve("@huggingface/tokenizers").replace(/\.cjs$/, ".mjs")).href
    );
    const tokenizer = new Tokenizer(
      JSON.parse(
        await readFile(join(modelRoot, manifest.text.name, manifest.text.tokenizer.path), "utf8"),
      ),
      {},
    );
    const tokens = tokenizer.encode("search_document: Libraries keep books and field notes.", {
      return_token_type_ids: true,
    });
    const tensor = (values: number[]) =>
      new ort.Tensor("int64", BigInt64Array.from(values, BigInt), [1, values.length]);
    inference = await ort.InferenceSession.create(
      join(modelRoot, manifest.text.name, manifest.text.model.path),
      { intraOpNumThreads: 2 },
    );
    const text = await inference.run({
      input_ids: tensor(tokens.ids),
      attention_mask: tensor(tokens.ids.map(() => 1)),
      token_type_ids: tensor(tokens.token_type_ids ?? tokens.ids.map(() => 0)),
    });
    assert.deepEqual(text.last_hidden_state.dims, [1, tokens.ids.length, 768]);
    assert(text.last_hidden_state.data.every(Number.isFinite));
    const states = text.last_hidden_state.data as Float32Array;
    const mean = Array.from({ length: 768 }, (_, at) => {
      let sum = 0;
      for (let from = at; from < states.length; from += 768) sum += states[from]!;
      return sum / tokens.ids.length;
    });
    const middle = mean.reduce((sum, value) => sum + value) / 768;
    const textVector = mean.map((value) => value - middle);
    await inference.release();
    inference = undefined;
    console.log("PASS packaged pinned text model CPU inference");

    // The app embeds on this thread, so its module has to resolve from inside the archive.
    const thread = new Worker(join(chunks, "text-inference-thread.mjs"), {
      workerData: { modelPath: join(modelRoot, manifest.text.name, manifest.text.model.path) },
    });
    try {
      const reply = once(thread, "message");
      thread.postMessage({
        id: 1,
        ids: tokens.ids,
        typeIds: tokens.ids.map(() => 0),
        mask: tokens.ids.map(() => 1),
      });
      const [{ dims, error }] = await reply;
      assert.deepEqual(dims, [1, tokens.ids.length, 768], error);
    } finally {
      await thread.terminate();
    }
    console.log("PASS packaged text inference thread");

    // Its failure on a bad address proves the extraction bundle loads inside the archive.
    const extraction = new Worker(join(chunks, "extract-url-thread.mjs"));
    try {
      extraction.postMessage("not a url");
      const [{ error }] = await once(extraction, "message");
      assert.match(error, /url/i);
    } finally {
      await extraction.terminate();
    }
    console.log("PASS packaged page extraction thread");

    const pixels = await sharp(thumbnail)
      .resize(224, 224, { fit: "cover" })
      .removeAlpha()
      .toColourspace("srgb")
      .raw()
      .toBuffer();
    const normalized = new Float32Array(3 * 224 * 224);
    const average = [0.4814547, 0.4578275, 0.4082107];
    const std = [0.26862954, 0.2613026, 0.2757771];
    for (let i = 0; i < 224 * 224; i++) {
      for (let c = 0; c < 3; c++)
        normalized[c * 224 * 224 + i] = (pixels[i * 3 + c] / 255 - average[c]) / std[c];
    }
    inference = await ort.InferenceSession.create(
      join(modelRoot, manifest.image.name, manifest.image.model.path),
      { intraOpNumThreads: 2 },
    );
    const vision = await inference.run({
      pixel_values: new ort.Tensor("float32", normalized, [1, 3, 224, 224]),
    });
    assert.equal(vision.last_hidden_state.dims[2], 768);
    assert(vision.last_hidden_state.data.every(Number.isFinite));
    console.log("PASS packaged pinned vision model CPU inference");

    // The Rust library service runs the same models and OCR data, in processes of its own.
    const service = join(
      resources,
      "library-service",
      windows ? "inkling-library.exe" : "inkling-library",
    );
    const ask = async (flags: string[], ...requests: object[]) => {
      const child = spawn(service, flags, { stdio: ["pipe", "pipe", "inherit"] });
      child.stdin.on("error", () => {});
      child.stdin.end(requests.map((request) => `${JSON.stringify(request)}\n`).join(""));
      const answers = [];
      for await (const line of createInterface({ input: child.stdout }))
        answers.push(JSON.parse(line));
      return answers;
    };
    const likeness = (bytes: string, expected: ArrayLike<number>) => {
      const vector = new Float32Array(new Uint8Array(Buffer.from(bytes, "base64")).buffer);
      assert.equal(vector.length, 768);
      const dot = (one: ArrayLike<number>, other: ArrayLike<number>) => {
        let sum = 0;
        for (let at = 0; at < 768; at++) sum += one[at]! * other[at]!;
        return sum;
      };
      return dot(vector, expected) / Math.sqrt(dot(vector, vector) * dot(expected, expected));
    };
    const runtime = join(unpacked, "node_modules/onnxruntime-node", modelRuntime());
    const file = (model: { name: string }, part: { path: string }) =>
      join(modelRoot, model.name, part.path);
    const textFiles = [
      file(manifest.text, manifest.text.model),
      file(manifest.text, manifest.text.tokenizer),
    ];
    const [textReady, ofText] = await ask(["--run-model", runtime, ...textFiles], {
      text: "search_document: Libraries keep books and field notes.",
    });
    assert.deepEqual(textReady, {});
    const textLikeness = likeness(ofText.bytes, textVector);
    assert(textLikeness > 0.9999, `the text vectors differ: ${textLikeness}`);

    const picture = join(scratch, "page.png");
    await writeFile(picture, thumbnail);
    const [imageReady, ofImage] = await ask(
      ["--run-model", runtime, file(manifest.image, manifest.image.model)],
      { path: picture },
    );
    assert.deepEqual(imageReady, {});
    const imageLikeness = likeness(ofImage.bytes, vision.last_hidden_state.data as Float32Array);
    assert(imageLikeness > 0.95, `the image vectors differ: ${imageLikeness}`);

    // The service hands the models to its worker on this answer.
    const [missing] = await ask(["--run-model", join(scratch, "missing"), ...textFiles]);
    assert.equal(typeof missing.reason, "string");
    console.log("PASS packaged Rust model inference", textLikeness, imageLikeness);

    const [read] = await ask(
      ["--read-text", join(languageDirectory, "4.0.0_best_int/eng.traineddata.gz")],
      { path: join(fixtures, "image-columns-01.png") },
    );
    assert.match(read.text.toLowerCase(), /field notes/);
    console.log("PASS packaged Rust OCR");
  } finally {
    await inference?.release();
    await worker?.terminate();
    await rm(scratch, { recursive: true, force: true });
  }
}
