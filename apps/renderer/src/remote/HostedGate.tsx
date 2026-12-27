import { ClerkProvider, Show, SignIn, useAuth } from "@clerk/react";
import { color, font, radius, space, text } from "@inkling/ui/tokens.stylex";
import * as stylex from "@stylexjs/stylex";
import { type ReactNode, useEffect, useSyncExternalStore } from "react";
import { forgetLibrary, type HostedStatus, hostedStatus, provideSessionToken } from "./hosted.ts";

const publishableKey = import.meta.env.VITE_CLERK_PUBLISHABLE_KEY as string | undefined;
// A build without Clerk talks to a signaling server that asks no one to sign in.
if (!publishableKey) provideSessionToken(async () => null);

/**
 * The hosted app opens only for a signed-in inkling account, and then only shows a
 * library this browser holds a pairing link for. Its data stays on the user's computer.
 */
export function HostedGate({ children }: { children: ReactNode }) {
  if (!publishableKey) return <Gate>{children}</Gate>;
  return (
    <ClerkProvider publishableKey={publishableKey}>
      <Show when="signed-out">
        <div {...stylex.props(styles.center)}>
          <SignIn routing="hash" />
        </div>
      </Show>
      <Show when="signed-in">
        <SessionToken />
        <Gate>{children}</Gate>
      </Show>
    </ClerkProvider>
  );
}

function SessionToken() {
  const { getToken } = useAuth();
  useEffect(() => provideSessionToken(() => getToken()), [getToken]);
  return null;
}

const messages: Record<Exclude<HostedStatus, "connected">, string> = {
  connecting: "Looking for your computer…",
  unreachable:
    "Found your computer, but this network won't allow a direct connection to it. Try another network, such as Wi-Fi. This page keeps trying.",
  offline: "Your computer is offline or inkling is closed. This page connects once it is back.",
  refused: "This link no longer opens your library. Copy a new one from inkling on your computer.",
  unpaired:
    "To use your library here, turn on access from other devices in inkling's Settings → Web access on your computer and open its link in this browser.",
};

function Gate({ children }: { children: ReactNode }) {
  const status = useSyncExternalStore(hostedStatus.subscribe, hostedStatus.get);
  if (status === "unpaired")
    return (
      <div {...stylex.props(styles.center)}>
        <p {...stylex.props(styles.message)}>{messages.unpaired}</p>
      </div>
    );
  return (
    <>
      {children}
      {status !== "connected" && (
        <div role="status" {...stylex.props(styles.banner)}>
          <span>{messages[status]}</span>
          {status === "refused" && (
            <button
              data-control="forget-library"
              type="button"
              onClick={forgetLibrary}
              {...stylex.props(styles.forget)}
            >
              Forget this library
            </button>
          )}
        </div>
      )}
    </>
  );
}

const styles = stylex.create({
  center: {
    minHeight: "100dvh",
    display: "grid",
    placeItems: "center",
    padding: space.s4,
    backgroundColor: color.app,
  },
  message: {
    maxWidth: "420px",
    color: color.ink,
    fontFamily: font.body,
    fontSize: text.md,
    lineHeight: 1.5,
    textAlign: "center",
  },
  banner: {
    position: "fixed",
    insetInline: space.s4,
    bottom: space.s4,
    marginInline: "auto",
    maxWidth: "520px",
    display: "flex",
    alignItems: "center",
    gap: space.s3,
    paddingBlock: space.s2,
    paddingInline: space.s4,
    borderRadius: radius.panel,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.borderStrong,
    backgroundColor: color.raised,
    color: color.ink,
    fontFamily: font.body,
    fontSize: text.sm,
    zIndex: 1000,
  },
  forget: {
    flexShrink: 0,
    paddingBlock: space.s1,
    paddingInline: space.s3,
    borderRadius: radius.round,
    borderWidth: 0,
    backgroundColor: color.hover,
    color: color.inkStrong,
    fontFamily: font.body,
    fontSize: text.sm,
    cursor: "pointer",
  },
});
