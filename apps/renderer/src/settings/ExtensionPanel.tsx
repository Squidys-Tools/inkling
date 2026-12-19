import { DropletIcon, FlashIcon, LinkIcon, UnlinkIcon, WebPageIcon } from "@inkling/ui/icons";
import { captureReceiverPorts } from "@inkling/contracts/capture";
import type { CaptureCompanionState, DesktopBridge } from "@inkling/contracts/desktop";
import * as stylex from "@stylexjs/stylex";
import { color, font, radius, space, text } from "@inkling/ui/tokens.stylex";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { SegmentedControl } from "@inkling/ui";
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
          <Pairing capture={desktop.capture} />
        ) : (
          <EmptyState icon={LinkIcon} title="Connect it from your computer.">
            Open Settings in inkling on the computer that keeps your library.
          </EmptyState>
        )}
      </PanelBody>
    </Panel>
  );
}

function Pairing({ capture }: { capture: DesktopBridge["capture"] }) {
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
      <CompanionSettings companion={capture.companion} />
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

const companionKey = ["captureCompanion"];
const onOffOptions = [
  { value: "off", label: "Off" },
  { value: "on", label: "On" },
] as const;
const wakeOptions = [
  { value: "wake", label: "Add now" },
  { value: "defer", label: "Add later" },
] as const;

function companionStatus(state: CaptureCompanionState) {
  if (state.status === "unsupported")
    return state.message ?? "This copy of inkling can’t catch saves while it’s closed.";
  if (state.status === "off")
    return state.message ?? "Off. A save opens inkling when it isn’t running.";
  if (state.status === "starting") return "Starting…";
  if (state.status === "running") return state.message ?? "On, and starts when you sign in.";
  if (state.status === "stopping") return "Stopping…";
  return state.message ?? "Couldn’t start catching saves in the background.";
}

function CompanionSettings({ companion }: { companion: DesktopBridge["capture"]["companion"] }) {
  const queryClient = useQueryClient();
  const change = useMutation({
    mutationFn: (apply: () => Promise<CaptureCompanionState>) => apply(),
    onMutate: () => queryClient.cancelQueries({ queryKey: companionKey }),
    onSuccess: (next) => queryClient.setQueryData(companionKey, next),
    onError: () => queryClient.invalidateQueries({ queryKey: companionKey }),
  });
  const read = useQuery({ queryKey: companionKey, queryFn: () => companion.state() });
  useEffect(
    () =>
      companion.onState((state) => {
        queryClient.setQueryData(companionKey, state);
      }),
    [companion, queryClient],
  );
  const state = read.data;
  const unsupported = state?.status === "unsupported";
  const busy = !state || change.isPending;
  const failed = change.isError || state?.status === "error";
  const shown = change.isError
    ? "Couldn’t change this. Try again, or reinstall inkling if it keeps failing."
    : state
      ? companionStatus(state)
      : "Checking…";

  return (
    <Section label="While inkling is closed">
      <CardRow
        title="Keep catching saves"
        description="A small helper waits in the system tray, so browser saves still reach your library while inkling is closed."
        action={
          <SegmentedControl
            name="companion-background"
            control="companion-background"
            label="Keep catching saves"
            options={onOffOptions}
            value={state?.enabled ? "on" : "off"}
            disabled={busy || unsupported}
            onChange={(value) => change.mutate(() => companion.set({ enabled: value === "on" }))}
            style={[inset.capsule, inset.onCard, styles.segmented]}
          />
        }
      >
        {shown && (
          <p role={failed ? "alert" : "status"} {...stylex.props(settingsText.status)}>
            {shown}
          </p>
        )}
      </CardRow>
      <CardRow
        title="When a save arrives"
        description="Add it right away, or hold it until you next open inkling."
        action={
          <SegmentedControl
            name="companion-wake"
            control="companion-wake"
            label="When a save arrives"
            options={wakeOptions}
            value={state?.wake ?? "wake"}
            disabled={busy || unsupported}
            onChange={(wake) => change.mutate(() => companion.set({ wake }))}
            style={[inset.capsule, inset.onCard, styles.segmented]}
          />
        }
      />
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
