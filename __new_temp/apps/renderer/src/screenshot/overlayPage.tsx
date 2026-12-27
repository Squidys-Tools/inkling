import { applyRootStyles } from "inkling-ui";
import type { ScreenshotOverlayBridge } from "inkling-library-core/screenshot";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { ScreenshotOverlay } from "./ScreenshotOverlay.tsx";

declare global {
  interface Window {
    inklingScreenshot?: ScreenshotOverlayBridge;
  }
}

const root = document.getElementById("root");
if (!root) throw new Error("screenshot.html has no #root");
applyRootStyles(root);

async function frame() {
  const bridge = window.inklingScreenshot;
  if (bridge) {
    const png = await bridge.frame();
    return png ? URL.createObjectURL(new Blob([new Uint8Array(png)], { type: "image/png" })) : null;
  }
  // The dev server has no desktop bridge: `?sample` shows a bundled seed screenshot as the frozen
  // screen. The parameter only switches it on; no URL from the page reaches the image.
  if (import.meta.env.DEV && new URLSearchParams(location.search).has("sample"))
    return (await import("../library/preview/seed-demo/seed-demo-screenshot-train-booking.png"))
      .default;
  return null;
}

const source = await frame();
if (source)
  createRoot(root).render(
    <StrictMode>
      <ScreenshotOverlay
        source={source}
        ready={() => window.inklingScreenshot?.ready()}
        choose={(choice) => window.inklingScreenshot?.choose(choice)}
      />
    </StrictMode>,
  );
// A frame that never arrives leaves nothing to choose from.
else window.inklingScreenshot?.choose({ kind: "cancel" });
