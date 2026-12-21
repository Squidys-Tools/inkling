import { useQuery } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { useEffect } from "react";
import { desktop } from "../desktop.ts";
import { libraryClient } from "../library/connection.ts";
import { firstScreenRendered } from "../shell/firstScreen.ts";

// Kept in the window's storage, which lives in the library's folder: once a library has
// seen the welcome, later launches open on it without waiting for the library process,
// which may still be opening a large database.
const seenKey = "welcome-seen";

function storedSeen() {
  try {
    return localStorage.getItem(seenKey) === "1";
  } catch {
    // Storage can be unavailable; the launch then asks the library, as a first one does.
    return false;
  }
}

const seenAtLaunch = desktop !== undefined && storedSeen();

/** Remembers that this library has seen the welcome, once the library has recorded it. */
export function rememberWelcomeSeen() {
  try {
    localStorage.setItem(seenKey, "1");
  } catch {
    // The next launch asks the library instead.
  }
}

/**
 * Decides once per launch whether the window opens on the welcome: on the
 * desktop app's first launch, when the library says onboarding is not
 * complete. A failed check counts as complete, so a library error never traps
 * the user in the welcome. The web preview never shows it.
 */
export function useFirstRun() {
  const navigate = useNavigate();
  // Keyed outside "library", so a restore or a library restart never asks again.
  const onboarding = useQuery({
    queryKey: ["onboardingCompleted"],
    queryFn: async () => (await libraryClient()).onboardingCompleted({}),
    enabled: desktop !== undefined && !seenAtLaunch,
  });
  const welcome = !seenAtLaunch && onboarding.data === false;
  const decided = !desktop || seenAtLaunch || !onboarding.isPending;
  useEffect(() => {
    if (onboarding.data) rememberWelcomeSeen();
  }, [onboarding.data]);
  useEffect(() => {
    if (!decided) return;
    // The welcome page reports its own first render.
    if (welcome) void navigate({ to: "/welcome", replace: true });
    else firstScreenRendered();
  }, [decided, welcome, navigate]);
}
