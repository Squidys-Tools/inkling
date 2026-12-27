import { useNavigate } from "@tanstack/react-router";
import { useEffect } from "react";
import { useCaptureState } from "../capture/capture.ts";
import { desktop } from "../desktop.ts";
import { libraryClient } from "../library/connection.ts";
import { addSamples } from "../onboarding/samples.ts";
import { rememberWelcomeSeen } from "../onboarding/useFirstRun.ts";
import { Welcome } from "../onboarding/Welcome.tsx";
import { firstScreenRendered } from "../shell/firstScreen.ts";

export function WelcomePage() {
  const navigate = useNavigate();
  useEffect(firstScreenRendered, []);
  // Seen once is enough: however the user leaves, the next launch opens on the library.
  useEffect(() => {
    if (desktop)
      void libraryClient()
        .then((client) => client.completeOnboarding({}))
        .then(rememberWelcomeSeen)
        .catch(() => undefined);
  }, []);
  const toLibrary = () => void navigate({ to: "/", replace: true });
  // A paste or a drop here saves as it would in the library, which then shows the new card.
  const saving = useCaptureState((state) => state.saving > 0);
  useEffect(() => {
    if (saving) void navigate({ to: "/", replace: true });
  }, [saving, navigate]);
  return (
    <Welcome
      onStartEmpty={toLibrary}
      onAddSamples={() => {
        toLibrary();
        void addSamples();
      }}
    />
  );
}
