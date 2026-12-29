import * as stylex from "@stylexjs/stylex";
import type { DemoThemeMode, JsIslandHandle } from "inkling-wasm/demo";
import { useEffect, useRef, useState } from "react";
import { paintColor } from "../tokens.stylex.ts";

export interface RuneDemoIslandProps {
  fullScreen?: boolean;
  theme?: DemoThemeMode;
}

type LoadState = "loading" | "ready" | { error: string };

export function RuneDemoIsland({ fullScreen = false, theme = "dark" }: RuneDemoIslandProps) {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const handleRef = useRef<JsIslandHandle | null>(null);
  const [shouldLoad, setShouldLoad] = useState(
    () => fullScreen || typeof IntersectionObserver === "undefined",
  );
  const [loadState, setLoadState] = useState<LoadState>("loading");

  const propsJson = JSON.stringify({ theme });
  const propsJsonRef = useRef(propsJson);

  useEffect(() => {
    if (shouldLoad) return;
    const el = hostRef.current;
    if (!el || typeof IntersectionObserver === "undefined") return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          setShouldLoad(true);
          observer.disconnect();
        }
      },
      { rootMargin: "400px 0px" },
    );
    observer.observe(el);
    return () => observer.disconnect();
  }, [shouldLoad]);

  useEffect(() => {
    if (!shouldLoad) return;
    const el = hostRef.current;
    if (!el) return;
    let cancelled = false;

    void import("inkling-wasm/demo")
      .then((mod) => mod.mountDemoIsland(el, JSON.parse(propsJsonRef.current)))
      .then((handle) => {
        if (cancelled) {
          handle.unmount();
          return;
        }
        handleRef.current = handle;
        setLoadState("ready");
      })
      .catch((err: unknown) => {
        if (cancelled) return;
        const message = err instanceof Error ? err.message : String(err);
        setLoadState({ error: message });
      });

    return () => {
      cancelled = true;
      handleRef.current?.unmount();
      handleRef.current = null;
    };
  }, [shouldLoad]);

  useEffect(() => {
    propsJsonRef.current = propsJson;
    handleRef.current?.update(propsJson);
  }, [propsJson]);

  return (
    <div {...stylex.props(s.shell, fullScreen ? s.shellFull : s.shellEmbedded)}>
      <div ref={hostRef} aria-label="Inkling live demo" {...stylex.props(s.canvasHost)} />
      {loadState !== "ready" ? (
        <div {...stylex.props(s.overlay)} aria-live="polite">
          {typeof loadState === "object" ? (
            <div {...stylex.props(s.messageBox)}>
              <p {...stylex.props(s.messageTitle)}>Could not start the browser demo</p>
              <p {...stylex.props(s.messageDetail)}>{loadState.error}</p>
            </div>
          ) : (
            <p {...stylex.props(s.loadingLabel)}>Loading Inkling…</p>
          )}
        </div>
      ) : null}
    </div>
  );
}

const s = stylex.create({
  shell: {
    position: "relative",
    width: "100%",
    backgroundColor: paintColor.frame,
    color: paintColor.cream,
    overflow: "hidden",
  },
  shellEmbedded: {
    height: "640px",
  },
  shellFull: {
    height: "calc(100svh - 76px)",
    minHeight: "640px",
  },
  canvasHost: {
    position: "relative",
    width: "100%",
    height: "100%",
  },
  overlay: {
    position: "absolute",
    inset: 0,
    display: "grid",
    placeItems: "center",
    backgroundColor: paintColor.frame,
    pointerEvents: "none",
  },
  loadingLabel: {
    margin: 0,
    fontSize: "14px",
    color: paintColor.cream72,
    letterSpacing: "0.01em",
  },
  messageBox: {
    display: "grid",
    gap: "8px",
    maxWidth: "420px",
    padding: "20px 24px",
    textAlign: "center",
  },
  messageTitle: {
    margin: 0,
    fontSize: "15px",
    fontWeight: 550,
    color: paintColor.cream,
  },
  messageDetail: {
    margin: 0,
    fontSize: "13px",
    color: paintColor.cream72,
  },
});
