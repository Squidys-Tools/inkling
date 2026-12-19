import { applyRootStyles } from "@inkling/ui";
import type { ScreenshotOverlayBridge } from "@inkling/contracts/screenshot";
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
  // The dev server has no desktop bridge: `?sample=<image url>` stands in for the frozen screen.
  return import.meta.env.DEV ? new URLSearchParams(location.search).get("sample") : null;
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
