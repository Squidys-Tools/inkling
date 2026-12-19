import type { QuickCaptureBridge } from "@inkling/contracts/quick-capture";
import { applyRootStyles, registerFonts } from "@inkling/ui";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { QuickCapturePanel } from "./QuickCapturePanel.tsx";

declare global {
  interface Window {
    inklingQuickCapture?: QuickCaptureBridge;
  }
}

const root = document.getElementById("root");
if (!root) throw new Error("quick-capture.html has no #root");
applyRootStyles(root);
registerFonts();

// The web preview has no main process, so `bun run dev` stands one in from the URL's hash.
const bridge =
  window.inklingQuickCapture ??
  (import.meta.env.DEV ? (await import("./previewBridge.ts")).previewBridge() : undefined);
if (bridge)
  createRoot(root).render(
    <StrictMode>
      <QuickCapturePanel bridge={bridge} />
    </StrictMode>,
  );
