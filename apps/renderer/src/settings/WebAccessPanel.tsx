import Copy01Icon from "@hugeicons/core-free-icons/Copy01Icon";
import GlobalIcon from "@hugeicons/core-free-icons/GlobalIcon";
import LinkSquare02Icon from "@hugeicons/core-free-icons/LinkSquare02Icon";
import Logout01Icon from "@hugeicons/core-free-icons/Logout01Icon";
import type { WebAccess } from "@inkling/contracts";
import type { RemoteAccess } from "@inkling/contracts/desktop";
import * as stylex from "@stylexjs/stylex";
import { color, font, radius, space, text } from "@inkling/ui/tokens.stylex";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { desktop } from "../desktop.ts";
import { libraryClient } from "../library/connection.ts";
import {
  ActionButton,
  Card,
  CardRow,
  EmptyState,
  Panel,
  PanelBody,
  settingsText,
  TextAction,
} from "./parts.tsx";
import { remoteAccessKey, RemoteAccessSection } from "./RemoteAccessSection.tsx";

const webAccessKey = ["webAccess"];

export function WebAccessPanel({ onClose }: { onClose: () => void }) {
  return (
    <Panel
      title="Web access"
      note="Open this library in a browser while inkling runs here."
      onClose={onClose}
    >
      <PanelBody>
        {desktop ? (
          <WebAccessControls />
        ) : (
          <EmptyState icon={GlobalIcon} title="Web access is set up on your computer.">
            Open Settings in the inkling app on the computer that keeps this library.
          </EmptyState>
        )}
      </PanelBody>
    </Panel>
  );
}

function WebAccessControls() {
  const queryClient = useQueryClient();
  const [confirmingReset, setConfirmingReset] = useState(false);
  const [notice, setNotice] = useState<{ text: string; failed: boolean } | null>(null);
  const access = useQuery({
    queryKey: webAccessKey,
    queryFn: async () => (await libraryClient()).webAccess({}),
  });
  const settle = (next: WebAccess) => queryClient.setQueryData(webAccessKey, next);
  const toggle = useMutation({
    mutationFn: async (enabled: boolean) => (await libraryClient()).setWebAccess({ enabled }),
    onSuccess: async (next) => {
      settle(next);
      setNotice(null);
      // Remote access is served through web access, so turning that off ends it too.
      const remote = queryClient.getQueryData<RemoteAccess>(remoteAccessKey);
      if (!next.enabled && remote?.enabled && desktop)
        queryClient.setQueryData(
          remoteAccessKey,
          await desktop.remoteAccess.set({ enabled: false, signalingUrl: remote.signalingUrl }),
        );
    },
    onError: () => setNotice({ text: "Could not change web access.", failed: true }),
  });
  const reset = useMutation({
    mutationFn: async () => (await libraryClient()).resetWebAccess({}),
    onSuccess: async (next) => {
      settle(next);
      setNotice({ text: "Signed out. Open the new link in each browser again.", failed: false });
      // Remote access holds the old key until it opens again with the new one.
      const remote = queryClient.getQueryData<RemoteAccess>(remoteAccessKey);
      if (remote?.enabled && desktop)
        queryClient.setQueryData(
          remoteAccessKey,
          await desktop.remoteAccess.set({ enabled: true, signalingUrl: remote.signalingUrl }),
        );
    },
    onError: () => setNotice({ text: "Could not sign the browsers out.", failed: true }),
  });

  const state = access.data;
  const url = state?.url ?? null;
  const address = url ? new URL(url).origin : null;
  const copy = () =>
    navigator.clipboard.writeText(url ?? "").then(
      () =>
        setNotice({ text: "Link copied. Keep it private: it signs a browser in.", failed: false }),
      () => setNotice({ text: "Could not copy the link.", failed: true }),
    );

  return (
    <>
      <Card>
        <CardRow
          title="Open in a browser"
          description={
            <span role="status">
              {access.isPending
                ? "Checking…"
                : state?.error
                  ? state.error
                  : address
                    ? `On at ${address}. Only this computer can reach it.`
                    : "Off. Nothing listens for browsers."}
            </span>
          }
          action={
            <ActionButton
              look={state?.enabled ? "plain" : "primary"}
              disabled={access.isPending || toggle.isPending}
              data-control="web-access"
              onClick={() => toggle.mutate(!state?.enabled)}
            >
              {state?.enabled ? "Turn off" : "Turn on"}
            </ActionButton>
          }
        />
        {url && (
          <CardRow
            title="Pairing link"
            description="Opening it signs that browser in. Anyone with the link can open your library."
            action={
              <div {...stylex.props(styles.actions)}>
                <ActionButton
                  icon={Copy01Icon}
                  data-control="copy-pairing-link"
                  onClick={() => void copy()}
                >
                  Copy link
                </ActionButton>
                <ActionButton
                  icon={LinkSquare02Icon}
                  data-control="open-pairing-link"
                  onClick={() => void desktop?.openExternal(url)}
                >
                  Open
                </ActionButton>
                <ActionButton
                  icon={Logout01Icon}
                  look="danger"
                  data-control="sign-out-browsers"
                  onClick={() => setConfirmingReset(true)}
                >
                  Sign out browsers
                </ActionButton>
              </div>
            }
          />
        )}
        {notice && (
          <p
            role={notice.failed ? "alert" : "status"}
            {...stylex.props(notice.failed ? styles.failed : settingsText.status, styles.notice)}
          >
            {notice.text}
          </p>
        )}
      </Card>
      {confirmingReset && (
        <section aria-label="Sign out every browser" {...stylex.props(styles.confirm)}>
          <p {...stylex.props(settingsText.status)}>
            Sign out every browser? The old link stops working.
          </p>
          <div {...stylex.props(styles.actions)}>
            <TextAction data-control="cancel-sign-out" onClick={() => setConfirmingReset(false)}>
              Cancel
            </TextAction>
            <ActionButton
              look="danger"
              data-control="confirm-sign-out"
              onClick={() => {
                setConfirmingReset(false);
                reset.mutate();
              }}
            >
              Sign out
            </ActionButton>
          </div>
        </section>
      )}
      {desktop && (
        <RemoteAccessSection
          bridge={desktop}
          onChanged={() => void queryClient.invalidateQueries({ queryKey: webAccessKey })}
        />
      )}
    </>
  );
}

const styles = stylex.create({
  actions: { display: "flex", flexWrap: "wrap", gap: space.s2 },
  notice: { paddingInline: space.s4, paddingBottom: space.s3 },
  failed: {
    margin: 0,
    fontFamily: font.body,
    fontSize: text.md,
    lineHeight: "19px",
    color: color.danger,
  },
  confirm: {
    display: "flex",
    flexShrink: 0,
    flexWrap: "wrap",
    alignItems: "center",
    justifyContent: "space-between",
    columnGap: space.s4,
    rowGap: space.s3,
    marginTop: space.s3,
    paddingInline: space.s4,
    paddingBlock: "14px",
    borderRadius: radius.tile,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.danger,
    backgroundColor: color.dangerSoft,
  },
});
