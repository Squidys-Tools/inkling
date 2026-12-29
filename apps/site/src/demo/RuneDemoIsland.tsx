import * as stylex from "@stylexjs/stylex";
import { useEffect, useRef, useState } from "react";
import type { DemoThemeMode, JsIslandHandle } from "inkling-wasm/demo";
import { paintColor } from "../tokens.stylex.ts";

export interface RuneDemoIslandProps {
  fullScreen?: boolean;
  theme?: DemoThemeMode;
}

/**
 * Mounts the real Rust Anomaly Rune desktop app compiled to WebAssembly (`inkling-demo-wasm`)
 * inside a DOM host container. Client-side dynamic import keeps TanStack Start SSR prerendering
 * completely clean while code-splitting the WASM bundle away from the initial landing payload.
 */
export function RuneDemoIsland({ fullScreen = false, theme = "dark" }: RuneDemoIslandProps) {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const handleRef = useRef<JsIslandHandle | null>(null);
  const [shouldLoad, setShouldLoad] = useState(fullScreen);
  const [status, setStatus] = useState<"idle" | "loading" | "ready" | "error">(
    fullScreen ? "loading" : "idle",
  );
  const [errorMessage, setErrorMessage] = useState<string | null>(null);

  const propsJson = JSON.stringify({ theme });
  const propsJsonRef = useRef(propsJson);
  propsJsonRef.current = propsJson;

  useEffect(() => {
    if (fullScreen || shouldLoad) return;
    const el = hostRef.current;
    if (!el || typeof IntersectionObserver === "undefined") {
      setShouldLoad(true);
      setStatus("loading");
      return;
    }
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          setShouldLoad(true);
          setStatus("loading");
          observer.disconnect();
        }
      },
      { rootMargin: "400px 0px" },
    );
    observer.observe(el);
    return () => observer.disconnect();
  }, [fullScreen, shouldLoad]);

  useEffect(() => {
    if (!shouldLoad) return;
    const el = hostRef.current;
    if (!el) return;
    let cancelled = false;
    setStatus("loading");
    setErrorMessage(null);

    void import("inkling-wasm/demo")
      .then((mod) => mod.mountDemoIsland(el, JSON.parse(propsJsonRef.current)))
      .then((handle) => {
        if (cancelled) {
          handle.unmount();
          return;
        }
        handleRef.current = handle;
        setStatus("ready");
      })
      .catch((err: unknown) => {
        if (cancelled) return;
        const message = err instanceof Error ? err.message : String(err);
        setErrorMessage(message);
        setStatus("error");
      });

    return () => {
      cancelled = true;
      handleRef.current?.unmount();
      handleRef.current = null;
    };
  }, [shouldLoad]);

  useEffect(() => {
    handleRef.current?.update(propsJson);
  }, [propsJson]);

  return (
    <div {...stylex.props(s.shell, fullScreen ? s.shellFull : s.shellEmbedded)}>
      <div
        ref={hostRef}
        aria-label="Inkling live demo"
        {...stylex.props(s.canvasHost)}
      />
      {status !== "ready" ? (
        <div {...stylex.props(s.overlay)} aria-live="polite">
          {status === "error" ? (
            <div {...stylex.props(s.messageBox)}>
              <p {...stylex.props(s.messageTitle)}>Could not start the browser demo</p>
              <p {...stylex.props(s.messageDetail)}>
                {errorMessage ?? "WebAssembly failed to initialize."}
              </p>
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
    backgroundColor: "#0a0a09",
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
    backgroundColor: "#0a0a09",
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
