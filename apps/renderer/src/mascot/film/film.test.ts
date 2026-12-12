import { describe, expect, test } from "bun:test";
import { FILMS, FILM_BY_ID, FILM_ORDER } from "./catalog.ts";
import { FACE_BY_ID } from "./faces.ts";
import { EASINGS, evaluate, track, wrapTime, type Film } from "./timeline.ts";

const film = (over: Partial<Film> = {}): Film => ({
  id: "t",
  duration: 2,
  loop: true,
  state: "inkling-drift",
  expression: "neutre",
  tracks: [],
  ...over,
});

describe("timeline", () => {
  test("keyframes interpolate with the segment's easing and clamp outside", () => {
    const f = film({
      tracks: [
        track("sag", [
          { t: 0, value: 0, ease: "linear" },
          { t: 1, value: 1 },
        ]),
      ],
    });
    expect(evaluate(f, 0).params.sag).toBe(0);
    expect(evaluate(f, 0.5).params.sag).toBeCloseTo(0.5, 5);
    expect(evaluate(f, 1.5).params.sag).toBe(1);
    const once = film({ loop: false, tracks: f.tracks });
    expect(evaluate(once, -1).params.sag).toBe(0);
  });

  test("a hold key keeps the previous value until the next key", () => {
    const f = film({
      tracks: [
        track("expression", [
          { t: 0, value: "neutre", ease: "hold" },
          { t: 1, value: "triste" },
        ]),
      ],
    });
    expect(evaluate(f, 0.9).expression).toBe("neutre");
    expect(evaluate(f, 1).expression).toBe("triste");
  });

  test("looping films wrap, and a loop point agrees with the start", () => {
    const f = film();
    expect(wrapTime(f, 2.25)).toBeCloseTo(0.25, 6);
    expect(wrapTime(f, -0.25)).toBeCloseTo(1.75, 6);
  });

  test("params clamp to their declared range", () => {
    const f = film({ tracks: [track("sag", [{ t: 0, value: 4 }])] });
    expect(evaluate(f, 0).params.sag).toBe(1);
  });

  test("every easings name is total on [0, 1]", () => {
    for (const ease of Object.values(EASINGS)) {
      for (const k of [0, 0.25, 0.5, 0.75, 1]) expect(Number.isFinite(ease(k))).toBe(true);
    }
  });
});

describe("catalog", () => {
  test("every film in the selector exists and evaluates without NaN", () => {
    for (const id of FILM_ORDER) {
      const found = FILM_BY_ID.get(id);
      expect(found).toBeDefined();
      for (let i = 0; i < 20; i++) {
        const frame = evaluate(found!, (i / 20) * found!.duration);
        expect(Number.isFinite(frame.params.sag + frame.params.burst + frame.params.squash)).toBe(
          true,
        );
      }
    }
  });

  test("every expression a film asks for has a face", () => {
    for (const f of FILMS) expect(FACE_BY_ID.has(f.expression)).toBe(true);
  });

  test("keyframes are sorted and inside the film", () => {
    for (const f of FILMS) {
      for (const t of f.tracks) {
        let last = -Infinity;
        for (const k of t.keys) {
          expect(k.t).toBeGreaterThanOrEqual(0);
          expect(k.t).toBeLessThanOrEqual(f.duration);
          expect(k.t).toBeGreaterThanOrEqual(last);
          last = k.t;
        }
      }
    }
  });
});
