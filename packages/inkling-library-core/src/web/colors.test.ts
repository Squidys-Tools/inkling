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

describe("web/colors charCode hex parser and LUT parity", () => {
  test("parses upper/lowercase hex with whitespace and rejects invalid lengths or chars", () => {
    expect(parseHexColor("  #0aF ")).toEqual([0, 170, 255]);
    expect(parseHexColor("#AbCdEf")).toEqual([0xab, 0xcd, 0xef]);
    expect(parseHexColor("#000000")).toEqual([0, 0, 0]);
    expect(parseHexColor("#FFFFFF")).toEqual([255, 255, 255]);
    expect(parseHexColor("#1234")).toBeNull();
    expect(parseHexColor("#12345g")).toBeNull();
    expect(parseHexColor("ffffff")).toBeNull();
    expect(parseHexColor("#/00")).toBeNull();
  });

  test("classifies integer and fractional RGB channels consistently", () => {
    expect(colorFamily(255, 0, 0)).toBe("red");
    expect(colorFamily(254.6, 0.4, 0.2)).toBe("red");
    expect(colorFamily(0, 128, 128)).toBe("teal");
    expect(colorFamily(255, 255, 255)).toBe("white");
    expect(colorFamily(0, 0, 0)).toBe("black");
  });
});
