import * as stylex from "@stylexjs/stylex";
import { paintColor } from "@inkling/ui/tokens.stylex";
import { gsap } from "gsap";
import { BODY, EYES } from "./blot-paths.ts";

// Seed each tile once so the reveal retraces the same wave as the cover.
const jitter = (index: number) => {
  const mixed = Math.imul(index + 1, 0x9e3779b1);
  return ((mixed ^ (mixed >>> 16)) >>> 0) / 2 ** 32;
};
const svgNs = "http://www.w3.org/2000/svg";
const classOf = (...styles: stylex.StyleXStyles[]) => stylex.props(...styles).className ?? "";
let busy = false;

function blotPicture() {
  const svg = document.createElementNS(svgNs, "svg");
  svg.setAttribute("viewBox", "-112 -118 224 224");
  const body = document.createElementNS(svgNs, "path");
  body.setAttribute("d", BODY);
  body.setAttribute("class", classOf(styles.body));
  svg.append(body);
  for (const eye of EYES) {
    const path = document.createElementNS(svgNs, "path");
    path.setAttribute("d", eye.d);
    path.setAttribute("transform", eye.transform);
    path.setAttribute("class", classOf(styles.eye));
    svg.append(path);
  }
  svg.setAttribute("class", classOf(styles.picture));
  return svg;
}

export function pixelPage(swap: () => void) {
  if (busy || window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
    swap();
    return;
  }
  busy = true;
  const columns = window.innerWidth <= 768 ? 9 : 18;
  const size = window.innerWidth / columns;
  const rows = Math.ceil(window.innerHeight / size);
  const layer = document.createElement("div");
  layer.className = classOf(styles.layer);
  layer.setAttribute("aria-hidden", "true");
  layer.style.gridTemplateColumns = `repeat(${columns}, 1fr)`;
  layer.style.gridAutoRows = `${size}px`;
  const cells = Array.from({ length: columns * rows }, (_, index) => {
    const cell = document.createElement("span");
    cell.className = classOf(
      index % 11 === 4 ? styles.cellDeep : index % 7 === 2 ? styles.cellLift : styles.cell,
    );
    layer.append(cell);
    return cell;
  });
  const blot = document.createElement("div");
  blot.className = classOf(styles.blot);
  blot.append(blotPicture());
  layer.append(blot);
  document.body.append(layer);

  const wave = (index: number) =>
    (rows - 1 - Math.floor(index / columns) + jitter(index) * 4) / (rows + 3);
  gsap.set(cells, { opacity: 0 });
  gsap.set(blot, { opacity: 0, scale: 0.4 });
  gsap
    .timeline({
      onComplete: () => {
        layer.remove();
        busy = false;
      },
    })
    .to(cells, { opacity: 1, duration: 0.001, stagger: (index: number) => wave(index) * 0.36 }, 0)
    .to(blot, { opacity: 1, scale: 1, duration: 0.24, ease: "back.out(2.2)" }, 0.2)
    .add(swap, 0.46)
    .to(blot, { opacity: 0, scale: 1.25, duration: 0.26 }, 0.74)
    .to(
      cells,
      { opacity: 0, duration: 0.001, stagger: (index: number) => wave(index) * 0.4 },
      0.74,
    );
}

const styles = stylex.create({
  layer: {
    position: "fixed",
    inset: 0,
    zIndex: 400,
    display: "grid",
    overflow: "hidden",
  },
  cell: {
    backgroundColor: paintColor.black,
    boxShadow: `0 0 0 0.6px ${paintColor.black}`,
  },
  cellLift: {
    backgroundColor: paintColor.pixelLift,
    boxShadow: `0 0 0 0.6px ${paintColor.pixelLift}`,
  },
  cellDeep: {
    backgroundColor: paintColor.pixelDeep,
    boxShadow: `0 0 0 0.6px ${paintColor.pixelDeep}`,
  },
  blot: {
    position: "absolute",
    left: "50%",
    top: "50%",
    width: "130px",
    height: "130px",
    margin: "-65px 0 0 -65px",
  },
  picture: { width: "100%", height: "100%", overflow: "visible" },
  body: { fill: paintColor.blot },
  eye: { fill: paintColor.night },
});
