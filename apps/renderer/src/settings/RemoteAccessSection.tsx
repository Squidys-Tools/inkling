import Copy01Icon from "@hugeicons/core-free-icons/Copy01Icon";
import LinkSquare02Icon from "@hugeicons/core-free-icons/LinkSquare02Icon";
import type { DesktopBridge, RemoteAccess } from "@inkling/contracts/desktop";
import { color, font, radius, space, text } from "@inkling/ui/tokens.stylex";
import * as stylex from "@stylexjs/stylex";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useEffect, useState } from "react";
import { ActionButton, CardRow, Section, settingsText, TextAction } from "./parts.tsx";

export const remoteAccessKey = ["remoteAccess"];

const statusText: Record<RemoteAccess["status"], string> = {
  off: "Off. Only browsers on this computer can open the library.",
  connecting: "Connecting…",
  online: "On. Open the link in a browser signed in to your inkling account.",
  error: "Could not connect.",
};

/**
 * Reaching the library from the hosted app, anywhere. The browser connects to this
 * computer directly; the signaling server only introduces them.
 */
export function RemoteAccessSection({
  bridge,
  onChanged,
}: {
  bridge: DesktopBridge;
  onChanged: () => void;
}) {
  const queryClient = useQueryClient();
  const [notice, setNotice] = useState<{ text: string; failed: boolean } | null>(null);
  const remote = useQuery({
    queryKey: remoteAccessKey,
    queryFn: () => bridge.remoteAccess.state(),
  });
  useEffect(
    () => bridge.remoteAccess.onState((next) => queryClient.setQueryData(remoteAccessKey, next)),
    [bridge, queryClient],
  );
  const change = useMutation({
    mutationFn: (next: { enabled: boolean; signalingUrl: string | null }) =>
      bridge.remoteAccess.set(next),
    onSuccess: (next) => {
      queryClient.setQueryData(remoteAccessKey, next);
      setNotice(null);
      // Turning this on turns web access on too.
      onChanged();
    },
    onError: (error) =>
      setNotice({
        text:
          error instanceof Error
            ? error.message.replace(/^Error invoking remote method '[^']+': (Error: )?/u, "")
            : "Could not change it.",
        failed: true,
      }),
  });

  const state = remote.data;
  const enabled = state?.enabled ?? false;
  const signalingUrl = state?.signalingUrl ?? null;
  const link = state?.status === "online" ? state.link : null;
  const copy = () =>
    navigator.clipboard.writeText(link ?? "").then(
      () =>
        setNotice({ text: "Link copied. Keep it private: it opens your library.", failed: false }),
      () => setNotice({ text: "Could not copy the link.", failed: true }),
    );

  return (
    <Section label="From anywhere">
      <CardRow
        title="Reach from anywhere"
        description={
          <span role="status">
            {remote.isPending
              ? "Checking…"
              : state?.status === "error"
                ? (state.message ?? statusText.error)
                : statusText[state?.status ?? "off"]}
          </span>
        }
        action={
          <ActionButton
            look={enabled ? "plain" : "primary"}
            aria-label={enabled ? "Turn off reach from anywhere" : "Turn on reach from anywhere"}
            disabled={remote.isPending || change.isPending}
            data-control="remote-access"
            onClick={() => change.mutate({ enabled: !enabled, signalingUrl })}
          >
            {enabled ? "Turn off" : "Turn on"}
          </ActionButton>
        }
      />
      {link && (
        <CardRow
          title="Link for your other devices"
          description="Your library stays on this computer, which must be on with inkling open. Browsers connect to it directly and encrypted."
          action={
            <div {...stylex.props(styles.actions)}>
              <ActionButton
                icon={Copy01Icon}
                aria-label="Copy link for your other devices"
                data-control="copy-remote-link"
                onClick={() => void copy()}
              >
                Copy link
              </ActionButton>
              <ActionButton
                icon={LinkSquare02Icon}
                aria-label="Open link for your other devices"
                data-control="open-remote-link"
                onClick={() => void bridge.openExternal(link)}
              >
                Open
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
      <details {...stylex.props(styles.advanced)}>
        <summary data-control="signaling-advanced" {...stylex.props(styles.summary)}>
          Advanced
        </summary>
        <SignalingServer
          key={signalingUrl ?? ""}
          current={signalingUrl}
          disabled={remote.isPending || change.isPending}
          onSave={(next) => change.mutate({ enabled, signalingUrl: next })}
        />
      </details>
    </Section>
  );
}

function SignalingServer({
  current,
  disabled,
  onSave,
}: {
  current: string | null;
  disabled: boolean;
  onSave: (signalingUrl: string | null) => void;
}) {
  const [draft, setDraft] = useState(current ?? "");
  const save = (event: FormEvent) => {
    event.preventDefault();
    onSave(draft.trim() ? draft.trim() : null);
  };
  return (
    <CardRow
      title="Signaling server"
      description={
        current
          ? "Yours. It only introduces browsers to this computer; your library never passes through it."
          : "Ours. It only introduces browsers to this computer; your library never passes through it. You can run your own from inkling's source. To skip it entirely, serve web access through Tailscale Serve or your own HTTPS proxy."
      }
    >
      <form onSubmit={save} {...stylex.props(styles.form)}>
        <input
          type="url"
          inputMode="url"
          placeholder="wss://signal.example.org"
          aria-label="Signaling server address"
          data-control="signaling-server"
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          disabled={disabled}
          {...stylex.props(styles.input)}
        />
        <ActionButton
          type="submit"
          data-control="save-signaling-server"
          disabled={disabled || draft.trim() === (current ?? "")}
        >
          Save
        </ActionButton>
        {current && (
          <TextAction
            disabled={disabled}
            data-control="default-signaling-server"
            onClick={() => onSave(null)}
          >
            Use ours
          </TextAction>
        )}
      </form>
    </CardRow>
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
  advanced: {
    borderTopWidth: 1,
    borderTopStyle: "solid",
    borderTopColor: color.border,
  },
  summary: {
    paddingInline: space.s4,
    paddingBlock: space.s3,
    fontFamily: font.body,
    fontSize: text.md,
    color: color.muted,
    cursor: "pointer",
  },
  form: {
    display: "flex",
    flexWrap: "wrap",
    alignItems: "center",
    gap: space.s2,
    marginTop: space.s3,
  },
  input: {
    flexGrow: 1,
    minWidth: "200px",
    height: "32px",
    paddingInline: space.s3,
    borderRadius: radius.control,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: { default: color.borderStrong, ":focus-visible": color.muted },
    backgroundColor: color.sunken,
    color: color.inkStrong,
    fontFamily: font.mono,
    fontSize: text.sm,
    outline: "none",
  },
});
