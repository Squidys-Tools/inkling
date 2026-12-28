import { describe, expect, test } from "bun:test";
import { colorFamily, colorFamilyFromHex, parseHexColor } from "./colors.ts";

describe("web/colors", () => {
  test("clamps out-of-range and non-finite RGB channels instead of producing NaN", () => {
    expect(colorFamily(0, 0, 0)).toBe("black");
    expect(colorFamily(255, 255, 255)).toBe("white");
    expect(colorFamily(-50, -100, -255)).toBe("black");
    expect(colorFamily(500, 999, 1200)).toBe("white");
    expect(colorFamily(Number.NaN, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY)).toBe(
      "black",
    );
    expect(colorFamily(300, -20, 0)).toBe(colorFamily(255, 0, 0));
    expect(colorFamily(0, 0, 400)).toBe(colorFamily(0, 0, 255));
  });

  test("parses valid 3-digit and 6-digit hex colors and rejects malformed hex inputs", () => {
    expect(parseHexColor("#fff")).toEqual([255, 255, 255]);
    expect(parseHexColor(" #0f8 ")).toEqual([0, 255, 136]);
    expect(parseHexColor("#1e40af")).toEqual([30, 64, 175]);
    expect(colorFamilyFromHex("#1e40af")).toBe("blue");
    expect(colorFamilyFromHex("#000")).toBe("black");
    expect(colorFamilyFromHex("#ffffff")).toBe("white");

    for (const malformed of [
      "",
      "   ",
      "#",
      "#12",
      "#1234",
      "#12345",
      "#1234567",
      "#gggggg",
      "1e40af",
      "rgb(0,0,0)",
      "#zzzzzz",
    ]) {
      expect(parseHexColor(malformed)).toBeNull();
      expect(colorFamilyFromHex(malformed)).toBeNull();
    }
  });
});
