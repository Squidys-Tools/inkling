// First, so a pairing link's token is gone before the router reads the hash.
import "./library/webHost.ts";
import "./remote/hosted.ts";
import { applyRootStyles, registerFonts } from "inkling-ui";
import { initGooWasm, initLayoutWasm, initMascotWasm, initSearchWasm } from "inkling-wasm";
import { QueryClientProvider } from "@tanstack/react-query";
import { RouterProvider } from "@tanstack/react-router";
import { lazy, StrictMode, Suspense } from "react";
import { createRoot } from "react-dom/client";
import { desktop } from "./desktop.ts";
import { setSidebarOpen } from "./libraryView/viewState.ts";
import { firstCards } from "./library/cards.ts";
import { startLibrarySync } from "./library/sync.ts";
import { watchPageStalls } from "./pageHealth.ts";
import { followLibraryChanges, queryClient } from "./queryClient.ts";
import { preloadPagesWhenIdle, router } from "./router.tsx";
import { followTheme } from "./settings/theme.ts";
import { firstScreen } from "./shell/firstScreen.ts";

const root = document.getElementById("root");
if (!root) throw new Error("index.html has no #root");
applyRootStyles(root);
// The site's demo of the app stays dark on the site's dark page.
if (import.meta.env.MODE !== "site") followTheme();
// The site's demo comes over the network, so each face loads when its text first shows.
registerFonts({ preload: import.meta.env.MODE !== "site" });
followLibraryChanges();
// The desktop app asks for the first cards while React renders the shell, not after.
if (desktop) {
  startLibrarySync();
  watchPageStalls();
}
// An open sidebar covers a phone-width library, so a narrow window starts on the compact rail.
if (matchMedia("(max-width: 780px)").matches) setSidebarOpen(false);

// Only the hosted app signs in, so other builds leave Clerk out entirely.
const HostedGate =
  import.meta.env.MODE === "hosted"
    ? lazy(() =>
        import("./remote/HostedGate.tsx").then(({ HostedGate }) => ({ default: HostedGate })),
      )
    : undefined;

const app = (
  <QueryClientProvider client={queryClient}>
    <RouterProvider router={router} />
  </QueryClientProvider>
);

// Instantiate every required Rust/WASM module before the first render — no silent JS fallbacks.
await Promise.all([initGooWasm(), initLayoutWasm(), initMascotWasm(), initSearchWasm()]);

createRoot(root).render(
  <StrictMode>
    {HostedGate ? (
      <Suspense fallback={null}>
        <HostedGate>{app}</HostedGate>
      </Suspense>
    ) : (
      app
    )}
  </StrictMode>,
);

// The window stays hidden until the screen it opens on has rendered, so a first
// launch shows the welcome without flashing the library before it. Not behind
// requestAnimationFrame: a hidden window gets about one frame a second.
void firstScreen.then(() => void desktop?.window.ready());
// A task after the next frame, the cards have painted: the end of the launch the log times.
if (desktop)
  void firstCards.then(() =>
    requestAnimationFrame(() => setTimeout(() => desktop?.window.cardsShown())),
  );
if (import.meta.env.MODE !== "site") preloadPagesWhenIdle();
