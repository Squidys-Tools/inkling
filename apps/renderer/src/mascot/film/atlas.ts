// The baked assets, by film id. VID and SPRITE are `?url` imports so the bundler
// emits them next to the code and the prerendered site keeps the same URLs.
import attentive from "./generated/attentive.webm?url";
import busyLight from "./generated/busy-light.webp?url";
import busy from "./generated/busy.webp?url";
import curious from "./generated/curious.webm?url";
import calmLight from "./generated/calm-light.webp?url";
import calm from "./generated/calm.webp?url";
import droopy from "./generated/droopy.webm?url";
import eyesLight from "./generated/eyes-light.webp?url";
import eyes from "./generated/eyes.webp?url";
import explosion from "./generated/explosion.webm?url";
import hero from "./generated/hero.webm?url";
import { ATLAS } from "./generated/manifest.ts";
import sadHd from "./generated/sad-hd.webm?url";
import sadLight from "./generated/sad-light.webp?url";
import sad from "./generated/sad.webp?url";
import stillLight from "./generated/still-light.webp?url";
import still from "./generated/still.webp?url";
import tide from "./generated/tide.webm?url";
import welcomeLight from "./generated/welcome-light.webm?url";
import welcome from "./generated/welcome.webm?url";
import wink from "./generated/wink.webm?url";

const URLS: Record<string, string> = {
  attentive,
  busy,
  calm,
  curious,
  droopy,
  explosion,
  eyes,
  hero,
  "sad-hd": sadHd,
  sad,
  still,
  tide,
  welcome,
  wink,
  "busy-light": busyLight,
  "calm-light": calmLight,
  "eyes-light": eyesLight,
  "sad-light": sadLight,
  "still-light": stillLight,
  "welcome-light": welcomeLight,
};

interface BakedFilm {
  id: string;
  kind: "sprite" | "video";
  box: number;
  /** Set for cropped sprites (the search eyes) where the cell is not square. */
  width?: number;
  height?: number;
  fps: number;
  frames: number;
  seconds: number;
  bytes: number;
  url: string;
}

const BAKED: Record<string, BakedFilm> = Object.fromEntries(
  Object.entries(ATLAS).map(([id, entry]) => [id, { ...entry, id, url: URLS[id] ?? "" }]),
);

export const baked = (id: string): BakedFilm | undefined => BAKED[id];
