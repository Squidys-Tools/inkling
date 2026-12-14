import BrowserIcon from "@hugeicons/core-free-icons/BrowserIcon";
import DropletIcon from "@hugeicons/core-free-icons/DropletIcon";
import FlashIcon from "@hugeicons/core-free-icons/FlashIcon";
import Link01Icon from "@hugeicons/core-free-icons/Link01Icon";
import Unlink03Icon from "@hugeicons/core-free-icons/Unlink03Icon";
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
          <EmptyState icon={Link01Icon} title="Pairing needs the desktop app.">
            Open Settings in the installed app to pair the browser extension.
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
          ? { text: "Extension receiver is reachable.", failed: false }
          : { text: "No answer from the receiver. Restart inkling and try again.", failed: true },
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
          <FlowNode icon={BrowserIcon} title="Your browser" detail="Chrome, Edge, Arc or Brave" />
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
                ? `Listening on 127.0.0.1:${port}. Nothing is sent anywhere else.`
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
                icon={Unlink03Icon}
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
  { value: "wake", label: "Open inkling" },
  { value: "defer", label: "Save quietly" },
] as const;

function companionStatus(state: CaptureCompanionState) {
  if (state.status === "unsupported")
    return state.message ?? "Background capture is not supported by this build.";
  if (state.status === "off")
    return state.message ?? "Off. Saves open inkling instead when it is not already running.";
  if (state.status === "starting") return "Starting the capture companion…";
  if (state.status === "running")
    return state.message ?? "Running on this computer and set to start at login.";
  if (state.status === "stopping") return "Stopping the capture companion…";
  return state.message ?? "The capture companion could not start.";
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
    ? "Couldn’t change background capture. Check the installation and try again."
    : state
      ? companionStatus(state)
      : "Loading background capture settings…";

  return (
    <Section label="While inkling is closed">
      <CardRow
        title="Keep inkling running in the background"
        description="A small companion stays in the system tray and starts at login. Browser saves still reach this library while inkling is closed."
        action={
          <SegmentedControl
            name="companion-background"
            control="companion-background"
            label="Keep inkling running in the background"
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
        description="Open inkling imports it now; in this build that can open a window. Save quietly leaves it in the inbox for your next launch."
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
  off: "receiver not running",
  busy: "ports taken",
};

const status = {
  waiting: "Checking the receiver…",
  on: "",
  off: "The receiver isn’t running, so the extension can’t reach inkling.",
  busy: "Other programs hold the ports the extension looks for, so its saves open inkling instead.",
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
