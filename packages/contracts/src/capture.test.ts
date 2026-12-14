import { expect, test } from "bun:test";
import fixture from "../fixtures/capture/utf16-truncation.json";
import { cutCapture } from "./capture.ts";

test("shared UTF-16 truncation vectors keep surrogate pairs whole", () => {
  for (const vector of fixture.quote) {
    expect(vector.maxUtf16Units).toBe(1_500);
    expect(cutCapture.quote(vector.input)).toBe(vector.expected);
  }
  for (const vector of fixture.attribution) {
    expect(vector.maxUtf16Units).toBe(240);
    expect(cutCapture.attribution(vector.input)).toBe(vector.expected);
  }
});
