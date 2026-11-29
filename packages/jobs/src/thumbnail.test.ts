import { expect, test } from "bun:test";
import sharp from "sharp";
import { nearIdenticalImages } from "@inkling/ingestion/image-fingerprint";
import {
  createImageThumbnail,
  dominantImageColors,
  imageFingerprint,
  inspectImage,
} from "./thumbnail.ts";

test("image thumbnails resize asynchronously and preserve source dimensions", async () => {
  const source = await sharp({
    create: { width: 1024, height: 768, channels: 3, background: "#335577" },
  })
    .png()
    .toBuffer();
  const thumbnail = await createImageThumbnail(source);
  const output = await sharp(thumbnail.bytes).metadata();

  expect(thumbnail).toMatchObject({ width: 1024, height: 768 });
  expect(output).toMatchObject({ width: 512, height: 384, format: "webp" });
});

test("compression preserves transparent pixels without enlarging or mutating originals", async () => {
  const source = await sharp({
    create: { width: 24, height: 12, channels: 4, background: { r: 50, g: 100, b: 150, alpha: 0 } },
  })
    .png()
    .toBuffer();
  const original = Buffer.from(source);
  const thumbnail = await createImageThumbnail(source);
  const decoded = await sharp(thumbnail.bytes)
    .ensureAlpha()
    .raw()
    .toBuffer({ resolveWithObject: true });
  expect(decoded.info).toMatchObject({ width: 24, height: 12, channels: 4 });
  expect(
    [...decoded.data].filter((_, index) => index % 4 === 3).every((alpha) => alpha === 0),
  ).toBe(true);
  expect(source).toEqual(original);
});

test("image thumbnails apply EXIF orientation before resizing", async () => {
  const source = await sharp({
    create: { width: 1024, height: 768, channels: 3, background: "#335577" },
  })
    .withMetadata({ orientation: 6 })
    .jpeg()
    .toBuffer();
  const thumbnail = await createImageThumbnail(source);
  const output = await sharp(thumbnail.bytes).metadata();

  expect(thumbnail).toMatchObject({ width: 768, height: 1024 });
  expect(output).toMatchObject({ width: 384, height: 512, format: "webp" });
});

test("inspecting an image reads the oriented size and refuses only what is not an image", async () => {
  const jpeg = await sharp({
    create: { width: 1024, height: 768, channels: 3, background: "#335577" },
  })
    .withMetadata({ orientation: 6 })
    .jpeg()
    .toBuffer();
  expect(await inspectImage(jpeg)).toEqual({ width: 768, height: 1024 });

  const panorama = await sharp({
    create: { width: 20_001, height: 1, channels: 3, background: "#335577" },
  })
    .png()
    .toBuffer();
  expect(await inspectImage(panorama)).toEqual({ width: 20_001, height: 1 });
  await expect(inspectImage(Buffer.from("definitely not an image"))).rejects.toThrow();
});

test("inspecting a BMP checks its header and leaves the size to the thumbnail", async () => {
  const bitmap = Buffer.alloc(26 + 8);
  bitmap.write("BM");
  bitmap.writeUInt32LE(bitmap.length, 2);
  bitmap.writeUInt32LE(26, 10);
  bitmap.writeUInt32LE(12, 14);
  bitmap.writeUInt16LE(2, 18);
  bitmap.writeUInt16LE(2, 20);
  bitmap.writeUInt16LE(1, 22);
  bitmap.writeUInt16LE(24, 24);
  expect(await inspectImage(bitmap)).toBeNull();

  // Past what a job would unpack, it is still saved, and its jobs stop at once.
  bitmap.writeUInt16LE(20_001, 18);
  bitmap.writeUInt16LE(20_000, 20);
  expect(await inspectImage(bitmap)).toBeNull();
  await expect(createImageThumbnail(bitmap)).rejects.toMatchObject({ permanent: true });
});

// regression: an image over 33.5 MP was refused at save, whatever its format's cost to read.
test("jobs read past the old limit, and stop at the limit their format can afford", async () => {
  const solid = (width: number, height: number) =>
    sharp({ create: { width, height, channels: 3, background: "#335577" } });
  const large = await solid(10_000, 5000).jpeg().toBuffer();
  expect(await createImageThumbnail(large)).toMatchObject({ width: 10_000, height: 5000 });

  // Only the header is read: a real 525 MP encode would take the whole test budget.
  const tooLarge = await solid(16, 16).jpeg().toBuffer();
  const frame = tooLarge.indexOf(Buffer.from([0xff, 0xc0]));
  tooLarge.writeUInt16BE(21_000, frame + 5);
  tooLarge.writeUInt16BE(25_000, frame + 7);
  expect(await inspectImage(tooLarge)).toEqual({ width: 25_000, height: 21_000 });
  await expect(createImageThumbnail(tooLarge)).rejects.toMatchObject({
    message: expect.stringContaining("too large"),
    permanent: true,
  });

  await expect(createImageThumbnail(Buffer.from("not an image"))).rejects.toMatchObject({
    permanent: true,
  });
});

test("OS/2 core-header BMP dimensions use their 16-bit fields", async () => {
  const width = 2;
  const height = 2;
  const rowBytes = 8;
  const pixels = Buffer.alloc(rowBytes * height, 0x66);
  const bitmap = Buffer.alloc(26 + pixels.length);
  bitmap.write("BM");
  bitmap.writeUInt32LE(bitmap.length, 2);
  bitmap.writeUInt32LE(26, 10);
  bitmap.writeUInt32LE(12, 14);
  bitmap.writeUInt16LE(width, 18);
  bitmap.writeUInt16LE(height, 20);
  bitmap.writeUInt16LE(1, 22);
  bitmap.writeUInt16LE(24, 24);
  pixels.copy(bitmap, 26);

  const thumbnail = await createImageThumbnail(bitmap);
  expect(thumbnail).toMatchObject({ width, height });
  expect((await sharp(thumbnail.bytes).metadata()).format).toBe("webp");
});

test("Sharp thumbnails retain BMP, GIF, ICO, JPEG, PNG, TIFF, and WebP inputs", async () => {
  const source = sharp({
    create: { width: 16, height: 16, channels: 3, background: "#335577" },
  });
  const png = await source.clone().png().toBuffer();
  const bmp = Buffer.alloc(54 + 16 * 16 * 3);
  bmp.write("BM");
  bmp.writeUInt32LE(bmp.length, 2);
  bmp.writeUInt32LE(54, 10);
  bmp.writeUInt32LE(40, 14);
  bmp.writeInt32LE(16, 18);
  bmp.writeInt32LE(16, 22);
  bmp.writeUInt16LE(1, 26);
  bmp.writeUInt16LE(24, 28);
  bmp.writeUInt32LE(16 * 16 * 3, 34);
  for (let index = 54; index < bmp.length; index += 3) {
    bmp[index] = 0x77;
    bmp[index + 1] = 0x55;
    bmp[index + 2] = 0x33;
  }
  const iconHeader = Buffer.alloc(22);
  iconHeader.writeUInt16LE(1, 2);
  iconHeader.writeUInt16LE(1, 4);
  iconHeader[6] = 16;
  iconHeader[7] = 16;
  iconHeader.writeUInt16LE(1, 10);
  iconHeader.writeUInt16LE(32, 12);
  iconHeader.writeUInt32LE(png.length, 14);
  iconHeader.writeUInt32LE(iconHeader.length, 18);
  const inputs = [
    ["bmp", bmp],
    ["gif", await source.clone().gif().toBuffer()],
    ["ico", Buffer.concat([iconHeader, png])],
    ["jpeg", await source.clone().jpeg().toBuffer()],
    ["png", png],
    ["tiff", await source.clone().tiff().toBuffer()],
    ["webp", await source.clone().webp().toBuffer()],
  ] as const;

  for (const [, bytes] of inputs) {
    const thumbnail = await createImageThumbnail(bytes);
    const output = await sharp(thumbnail.bytes).metadata();
    expect(thumbnail).toMatchObject({ width: 16, height: 16 });
    expect(output.format).toBe("webp");
  }

  const oversizedPng = Buffer.from(png);
  oversizedPng.writeUInt32BE(20_001, 16);
  oversizedPng.writeUInt32BE(20_001, 20);
  await expect(createImageThumbnail(Buffer.concat([iconHeader, oversizedPng]))).rejects.toThrow(
    "too large",
  );
});

test("image colors report each family's share of the pixels, largest first", async () => {
  const red = await sharp({ create: { width: 30, height: 64, channels: 3, background: "#d01818" } })
    .png()
    .toBuffer();
  const source = await sharp({
    create: { width: 64, height: 64, channels: 4, background: { r: 30, g: 60, b: 200, alpha: 1 } },
  })
    .composite([{ input: red, left: 0, top: 0 }])
    .png()
    .toBuffer();

  const { palette, colors } = await dominantImageColors(source);

  expect(palette).toHaveLength(5);
  expect(colors).toEqual([
    { family: "blue", coverage: 0.531 },
    { family: "red", coverage: 0.469 },
  ]);
});

test("a re-encoded or resized copy fingerprints as near-identical, a small edit does not", async () => {
  // Rows of dark blocks stand in for text: no fonts, so it renders the same on every machine.
  const page = (extra = "") =>
    Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="1440" height="900">
      <rect width="100%" height="100%" fill="#f6f6f6"/><rect x="1000" y="120" width="360" height="240" fill="#36c"/>
      ${Array.from({ length: 216 }, (_, i) => `<rect x="${40 + (i % 9) * 90}" y="${40 + Math.floor(i / 9) * 34}" width="${40 + ((i * 13) % 35)}" height="14" fill="#222"/>`).join("")}
      ${extra}</svg>`);
  const original = await sharp(page()).png().toBuffer();
  const fingerprint = await imageFingerprint(original);
  if (!fingerprint) throw new Error("the page did not fingerprint");
  const empty = { coarse: new Uint8Array(), fingerprint: new Uint8Array() };
  const near = async (bytes: Buffer) =>
    nearIdenticalImages(fingerprint, (await imageFingerprint(bytes)) ?? empty);

  for (const copy of [
    await sharp(original).jpeg({ quality: 60 }).toBuffer(),
    await sharp(original).webp({ quality: 75 }).toBuffer(),
    await sharp(original).resize(720).jpeg({ quality: 80 }).toBuffer(),
    await sharp(original).resize(2000).png().toBuffer(),
  ])
    expect(await near(copy)).toBe(true);
  const word = '<rect x="1100" y="600" width="40" height="10" fill="#222"/>';
  expect(await near(await sharp(page(word)).png().toBuffer())).toBe(false);
  // Gray is all the fine grid sees; the coarse colors keep a recolored copy apart.
  expect(await near(await sharp(original).modulate({ hue: 120 }).png().toBuffer())).toBe(false);
  expect(await imageFingerprint(Buffer.from("not an image"))).toBeNull();
});
