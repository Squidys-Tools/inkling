import { DropletIcon, FlashIcon, LinkIcon, UnlinkIcon, WebPageIcon } from "inkling-ui/icons";
import { captureReceiverPorts } from "inkling-library-core/capture";
import type { BackgroundState, DesktopBridge } from "inkling-library-core/desktop";
import * as stylex from "@stylexjs/stylex";
import { color, font, radius, space, text } from "inkling-ui/tokens.stylex";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { SegmentedControl } from "inkling-ui";
import { desktop } from "../desktop.ts";
import {
  ActionButton,
  Card,
  CardRow,
  EmptyState,
  Flow,
  FlowLink,
  FlowNode,
  inset,
  Panel,
  PanelBody,
  Section,
  settingsText,
  TextAction,
} from "./parts.tsx";

export function ExtensionPanel({ onClose }: { onClose: () => void }) {
  return (
    <Panel
      title="Browser extension"
      note="Save pages without leaving the browser."
      onClose={onClose}
    >
      <PanelBody>
        {desktop ? (
          <Pairing capture={desktop.capture} background={desktop.background} />
        ) : (
          <EmptyState icon={LinkIcon} title="Connect it from your computer.">
            Open Settings in inkling on the computer that keeps your library.
          </EmptyState>
        )}
      </PanelBody>
    </Panel>
  );
}

function Pairing({
  capture,
  background,
}: {
  capture: DesktopBridge["capture"];
  background: DesktopBridge["background"];
}) {
  const [confirmingRenew, setConfirmingRenew] = useState(false);
  const [notice, setNotice] = useState<{ text: string; failed: boolean } | null>(null);
  const receiver = useQuery({ queryKey: ["captureReceiver"], queryFn: () => capture.receiver() });
  const test = useMutation({
    mutationFn: () => capture.testReceiver().catch(() => false),
    onSuccess: (reachable) =>
      setNotice(
        reachable
          ? { text: "The extension can reach inkling.", failed: false }
          : {
              text: "The extension can’t reach inkling. Restart inkling and try again.",
              failed: true,
            },
      ),
  });
  const renew = useMutation({
    mutationFn: () => capture.regeneratePairingToken(),
    onSuccess: () =>
      setNotice({ text: "Disconnected. Press Connect in the extension again.", failed: false }),
    onError: () => setNotice({ text: "Could not disconnect the browsers.", failed: true }),
  });
  const port = receiver.data?.running ? receiver.data.port : null;
  const state: keyof typeof linkLabel = receiver.isPending
    ? "waiting"
    : port === null
      ? "off"
      : captureReceiverPorts.includes(port)
        ? "on"
        : "busy";

  return (
    <>
      <Card>
        <Flow>
          <FlowNode icon={WebPageIcon} title="Your browser" detail="Chrome, Edge, Arc or Brave" />
          <FlowLink tone={linkTone[state]} label={linkLabel[state]} />
          <FlowNode
            icon={DropletIcon}
            title="inkling"
            detail={port === null ? "Not listening" : `127.0.0.1:${port}`}
            strong
          />
        </Flow>
        <CardRow
          title="Connection"
          description={
            <span role="status">
              {state === "on"
                ? "Ready for saves from your browser. They go nowhere else."
                : status[state]}
            </span>
          }
          action={
            <div {...stylex.props(styles.actions)}>
              <ActionButton
                icon={FlashIcon}
                disabled={port === null || test.isPending}
                data-control="test-extension"
                onClick={() => test.mutate()}
              >
                {test.isPending ? "Testing…" : "Test connection"}
              </ActionButton>
              <ActionButton
                icon={UnlinkIcon}
                look="danger"
                data-control="disconnect-browsers"
                onClick={() => setConfirmingRenew(true)}
              >
                Disconnect browsers
              </ActionButton>
            </div>
          }
        >
          {notice && (
            <p
              role={notice.failed ? "alert" : "status"}
              {...stylex.props(notice.failed ? styles.failed : settingsText.status)}
            >
              {notice.text}
            </p>
          )}
        </CardRow>
      </Card>
      <BackgroundSettings background={background} />
      {confirmingRenew && (
        <section aria-label="Disconnect every browser" {...stylex.props(styles.confirm)}>
          <p {...stylex.props(settingsText.status)}>
            Disconnect every browser? Each one will need to connect again.
          </p>
          <div {...stylex.props(styles.actions)}>
            <TextAction data-control="cancel-disconnect" onClick={() => setConfirmingRenew(false)}>
              Cancel
            </TextAction>
            <ActionButton
              look="danger"
              data-control="confirm-disconnect"
              onClick={() => {
                setConfirmingRenew(false);
                renew.mutate();
              }}
            >
              Disconnect
            </ActionButton>
          </div>
        </section>
      )}
      <Section label="Add a browser">
        <CardRow
          title="Press Connect in the extension, then allow it here"
          description="Each browser connects once. Saves go straight to this library."
        />
      </Section>
    </>
  );
}

const backgroundKey = ["background"];
const onOffOptions = [
  { value: "off", label: "Off" },
  { value: "on", label: "On" },
] as const;

function backgroundStatus(state: BackgroundState) {
  if (state.status === "unsupported")
    return state.message ?? "This copy of inkling can’t keep running after you quit.";
  if (state.status === "off") return state.message ?? "Off. Quitting closes inkling completely.";
  if (state.status === "on") return state.message ?? "On, and starts when you sign in.";
  return state.message ?? "Couldn’t keep inkling running.";
}

function BackgroundSettings({ background }: { background: DesktopBridge["background"] }) {
  const queryClient = useQueryClient();
  const change = useMutation({
    mutationFn: (enabled: boolean) => background.set(enabled),
    onMutate: () => queryClient.cancelQueries({ queryKey: backgroundKey }),
    onSuccess: (next) => queryClient.setQueryData(backgroundKey, next),
    onError: () => queryClient.invalidateQueries({ queryKey: backgroundKey }),
  });
  const read = useQuery({ queryKey: backgroundKey, queryFn: () => background.state() });
  useEffect(
    () =>
      background.onState((state) => {
        queryClient.setQueryData(backgroundKey, state);
      }),
    [background, queryClient],
  );
  const state = read.data;
  const unsupported = state?.status === "unsupported";
  const failed = change.isError || state?.status === "error";
  const shown = change.isError
    ? "Couldn’t change this. Try again."
    : state
      ? backgroundStatus(state)
      : "Checking…";

  return (
    <Section label="After you quit">
      <CardRow
        title="Keep running in the tray"
        description="Quitting closes the window and frees its memory. Browser saves still reach your library and are still processed."
        action={
          <SegmentedControl
            name="keep-running"
            control="keep-running"
            label="Keep running in the tray"
            options={onOffOptions}
            value={state?.enabled ? "on" : "off"}
            disabled={!state || change.isPending || unsupported}
            onChange={(value) => change.mutate(value === "on")}
            style={[inset.capsule, inset.onCard, styles.segmented]}
          />
        }
      >
        <p role={failed ? "alert" : "status"} {...stylex.props(settingsText.status)}>
          {shown}
        </p>
      </CardRow>
    </Section>
  );
}

const linkLabel = {
  waiting: "checking…",
  on: "listening · stays on this computer",
  off: "not connected",
  busy: "blocked",
};

const status = {
  waiting: "Checking the receiver…",
  on: "",
  off: "The extension can’t reach inkling. Restart inkling to fix it.",
  busy: "Another program is using the extension’s ports, so saves open inkling instead.",
};

const linkTone = {
  waiting: "muted",
  on: "success",
  off: "danger",
  busy: "accent",
} as const;

const styles = stylex.create({
  actions: { display: "flex", flexWrap: "wrap", gap: space.s2 },
  segmented: { flexShrink: 0 },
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
