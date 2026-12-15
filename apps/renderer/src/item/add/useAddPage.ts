import { useNavigate } from "@tanstack/react-router";
import { useRef, useState } from "react";
import { captureDestination, reportCaptureError, saveCaptured } from "../../capture/capture.ts";
import { errorMessage } from "../../library/errors.ts";
import { useStepBack } from "../navigation.ts";
import { useEscape } from "../useEscape.ts";
import { useMounted } from "../useMounted.ts";

/** Shown after "Couldn’t save this yet:" when a link is not a web address. */
export const notAddress = "enter a web address, such as example.com.";

/**
 * Leaving and saving for an Add page. Back returns and keeps the draft;
 * a save puts the new card at the top of the library, selects it and returns.
 */
export function useAddPage({ onEscape }: { onEscape?: () => void } = {}) {
  const navigate = useNavigate();
  const stepBack = useStepBack();
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  // A second Enter can land before `saving` re-renders, so a ref keeps one save at a time.
  const busy = useRef(false);
  const destination = useRef(captureDestination());
  const mounted = useMounted();
  // Leaving waits for a save in flight, which leaves by itself when it lands.
  const leave = () => {
    if (!busy.current) stepBack(() => void navigate({ to: "/" }));
  };
  useEscape(onEscape ?? leave);

  /** Resolves true once saved; a failure is shown as `error` and rethrown for the caller. */
  const save = async (write: Parameters<typeof saveCaptured>[0]) => {
    if (busy.current) return false;
    busy.current = true;
    setSaving(true);
    setError(null);
    let existing: string | null;
    try {
      existing = await saveCaptured(write, destination.current);
    } catch (saveError) {
      setError(errorMessage(saveError));
      reportCaptureError(errorMessage(saveError));
      throw saveError;
    } finally {
      busy.current = false;
      setSaving(false);
    }
    // Back or a sidebar click may already have taken the user elsewhere.
    if (!mounted.current) return true;
    // A capture the library already had opens that item in this page's place.
    if (existing) void navigate({ to: "/item/$id", params: { id: existing }, replace: true });
    else leave();
    return true;
  };
  return { error, saving, save, leave, reject: setError };
}
