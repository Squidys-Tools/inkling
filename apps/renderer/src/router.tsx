import {
  createHashHistory,
  createRootRoute,
  createRoute,
  createRouter,
  lazyRouteComponent,
  redirect,
} from "@tanstack/react-router";
import { preloadContextMenu } from "./menu/contextMenu.tsx";
import { LibraryRoute } from "./pages/LibraryRoute.tsx";
import { isSettingsSection, type SettingsSection } from "./settings/sections.ts";
import { AppShell } from "./shell/AppShell.tsx";

const root = createRootRoute({
  component: AppShell,
  // The open settings sheet is part of the URL, so back closes it and forward reopens it.
  validateSearch: ({ settings }): { settings?: SettingsSection } =>
    isSettingsSection(settings) ? { settings } : {},
});
const page = <const Path extends string>(
  path: Path,
  load: () => Promise<Record<string, unknown>>,
  name: string,
) => createRoute({ getParentRoute: () => root, path, component: lazyRouteComponent(load, name) });

const library = <const Path extends string>(path: Path) =>
  createRoute({ getParentRoute: () => root, path, component: LibraryRoute });

// The library grid stays mounted under every page in the stage (see AppShell),
// so "/", "/space/$id" and "/trash" only choose what it shows, and closing
// an item returns to the same scroll position. They draw nothing, so they load
// with the app: a lazy chunk would hold the first render back a round trip.
const routes = [
  library("/"),
  library("/space/$id"),
  library("/trash"),
  // The Trash was the Archive, and old links and programs still name it.
  createRoute({
    getParentRoute: () => root,
    path: "/archive",
    beforeLoad: () => {
      throw redirect({ to: "/trash", replace: true });
    },
  }),
  page("/item/$id", () => import("./pages/ItemPage.tsx"), "ItemPage"),
  page("/item/$id/read", () => import("./pages/ReaderPage.tsx"), "ReaderPage"),
  page("/item/$id/write", () => import("./pages/FocusPage.tsx"), "FocusPage"),
  page("/add/note", () => import("./pages/AddNotePage.tsx"), "AddNotePage"),
  page("/add/quote", () => import("./pages/AddQuotePage.tsx"), "AddQuotePage"),
  createRoute({
    getParentRoute: () => root,
    path: "/shuffle",
    // `space` scopes the session to one Space; without it, the whole library.
    validateSearch: ({ space }): { space?: string } =>
      typeof space === "string" && space ? { space } : {},
    component: lazyRouteComponent(() => import("./pages/ShufflePage.tsx"), "ShufflePage"),
  }),
  page("/welcome", () => import("./pages/WelcomePage.tsx"), "WelcomePage"),
  // A design sheet for development; builds drop it, and its chunk with it.
  ...(import.meta.env.DEV
    ? [page("/dev/design", () => import("./pages/DesignPage.tsx"), "DesignPage")]
    : []),
] as const;

// Hash history works on app://local/index.html and on the web preview alike.
export const router = createRouter({
  routeTree: root.addChildren(routes),
  history: createHashHistory(),
  defaultPreload: "intent",
});

declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router;
  }
}

/** Loads every page's code once the app is idle, so no first visit waits on a chunk. */
export function preloadPagesWhenIdle() {
  // requestIdleCallback needs Safari 18.4; the site demo and web preview run on older.
  const schedule = window.requestIdleCallback?.bind(window) ?? setTimeout;
  schedule(() => {
    for (const route of routes) void router.loadRouteChunk(route);
    preloadContextMenu();
  });
}
