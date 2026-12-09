import * as stylex from "@stylexjs/stylex";
import { landingColor } from "@inkling/ui/tokens.stylex";
import { useCallback, useEffect, useRef } from "react";

// This trusted same-origin renderer stays mounted from the first mask through interaction.
function syncRevealDocument(doc: Document | null | undefined, active: boolean, calm: boolean) {
  const root = doc?.documentElement;
  if (!root) return;
  root.dataset.revealMotion = calm ? "calm" : "full";
  root.dataset.reveal = active ? "open" : "masked";
}

// Hides the demo's search field while the mask still covers them.
// The search field is hidden whole: its glass surface is a sibling of the label.
function prepareRevealDocument(doc: Document | null | undefined): doc is Document {
  if (!doc?.head || new URL(doc.URL).pathname !== "/demo/") return false;
  if (!doc.getElementById("embedded-reveal-chrome")) {
    const style = doc.createElement("style");
    style.id = "embedded-reveal-chrome";
    style.textContent = `div:has(>label input[type=search]){transition:opacity 180ms ease-out}
      html[data-reveal=masked] div:has(>label input[type=search]){opacity:0;pointer-events:none}
      html[data-reveal-motion=calm] div:has(>label input[type=search]){transition:none}
      @media(prefers-reduced-motion:reduce){div:has(>label input[type=search]){transition:none}}`;
    doc.head.appendChild(style);
  }
  return true;
}

const routedViews = new WeakSet<Window>();

// The live demo scrolls its own grid, so without this a wheel over it stops the page
// partway through the reveal and the grid rubber-bands under the half-open mask.
function routeRevealWheel(doc: Document, onWheel: (event: WheelEvent) => boolean) {
  const view = doc.defaultView;
  if (!view || routedViews.has(view)) return;
  routedViews.add(view);
  view.addEventListener(
    "wheel",
    (event) => {
      if (!event.ctrlKey && onWheel(event)) event.preventDefault();
    },
    { passive: false },
  );
}

export function DemoLibrary({
  active,
  calm,
  loaded,
  requested,
  onLoad,
  onWheel,
}: {
  active: boolean;
  calm: boolean;
  loaded: boolean;
  requested: boolean;
  onLoad: () => void;
  onWheel: (event: WheelEvent) => boolean;
}) {
  const frame = useRef<HTMLIFrameElement | null>(null);
  const wheel = useRef(onWheel);
  useEffect(() => {
    wheel.current = onWheel;
  }, [onWheel]);
  const attachFrame = useCallback(
    (node: HTMLIFrameElement | null) => {
      frame.current = node;
      const doc = node?.contentDocument;
      // A prerendered iframe may finish before React attaches its load handler.
      if (doc?.readyState === "complete" && prepareRevealDocument(doc)) {
        routeRevealWheel(doc, (event) => wheel.current(event));
        onLoad();
      }
    },
    [onLoad],
  );
  useEffect(() => {
    if (loaded) syncRevealDocument(frame.current?.contentDocument, active, calm);
  }, [active, loaded, calm]);
  const ready = () => {
    const doc = frame.current?.contentDocument;
    if (!prepareRevealDocument(doc)) return;
    routeRevealWheel(doc, (event) => wheel.current(event));
    syncRevealDocument(doc, active, calm);
    onLoad();
  };
  return (
    <div
      aria-hidden={!active}
      inert={!active}
      {...stylex.props(
        styles.live,
        active && styles.active,
        calm && styles.still,
        !loaded && styles.loading,
      )}
    >
      <iframe
        ref={attachFrame}
        title="Interactive inkling library"
        src={requested ? "/demo/" : undefined}
        // oxlint-disable-next-line react/iframe-missing-sandbox -- same-origin is deliberate for this trusted same-origin demo.
        sandbox="allow-scripts allow-same-origin allow-forms"
        referrerPolicy="no-referrer"
        // oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- the live demo takes focus only while it is active.
        tabIndex={active ? 0 : -1}
        onLoad={ready}
        {...stylex.props(styles.frame)}
      />
    </div>
  );
}

const styles = stylex.create({
  live: {
    position: "absolute",
    inset: 0,
    zIndex: 1,
    // A nonzero but imperceptible opacity keeps the loaded iframe rasterized;
    // zero lets browsers defer that expensive first paint until the reveal.
    opacity: 0.001,
    transitionProperty: "opacity",
    transitionDuration: "0.18s",
    borderRadius: "inherit",
    pointerEvents: "none",
  },
  active: { opacity: 1, pointerEvents: "auto" },
  still: { transitionDuration: "0s" },
  loading: { visibility: "hidden" },
  frame: {
    boxSizing: "border-box",
    display: "block",
    width: "100%",
    height: "100%",
    borderStyle: "none",
    borderRadius: "inherit",
    backgroundColor: landingColor.demo,
    outline: { default: null, ":focus-visible": `3px solid ${landingColor.ink}` },
    outlineOffset: { default: null, ":focus-visible": "-4px" },
  },
});
