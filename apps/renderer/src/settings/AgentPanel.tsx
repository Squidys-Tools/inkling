import { CodeIcon, CopyIcon } from "@inkling/ui/icons";
import type { AgentSetup, AiApp, AiConnection } from "@inkling/contracts/desktop";
import type { ControlId } from "@inkling/contracts/controls";
import type { AgentAccess } from "@inkling/contracts/agent";
import * as stylex from "@stylexjs/stylex";
import { color, font, motion, radius, space, text } from "@inkling/ui/tokens.stylex";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { confirm } from "../shell/confirm.ts";
import antigravityIcon from "./app-icons/antigravity.svg";
import claudeCodeIcon from "./app-icons/claude-code.svg";
import claudeIcon from "./app-icons/claude.svg";
import cursorIcon from "./app-icons/cursor.svg";
import grokIcon from "./app-icons/grok.svg";
import lmStudioIcon from "./app-icons/lmstudio.svg";
import openAiIcon from "./app-icons/openai.svg";
import vsCodeIcon from "./app-icons/vscode.svg";
import { Button, SegmentedControl } from "@inkling/ui";
import { desktop } from "../desktop.ts";
import { libraryClient } from "../library/connection.ts";
import {
  ActionButton,
  CardRow,
  EmptyState,
  inset,
  Panel,
  PanelBody,
  Section,
  settingsText,
} from "./parts.tsx";

const agentAccessKey = ["agentAccess"];
const agentSetupKey = ["agentSetup"];
const aiAppsKey = ["aiApps"];
// The key `RustServiceSection` writes, so switching there shows here.
const rustServiceKey = ["rust-service"];

export function AgentPanel({ onClose }: { onClose: () => void }) {
  return (
    <Panel
      title="AI tools"
      note="Let an AI app you already use search your library."
      onClose={onClose}
    >
      <PanelBody>
        {desktop ? (
          <AgentControls />
        ) : (
          <EmptyState icon={CodeIcon} title="Turn this on from your computer.">
            Open Settings in inkling on the computer that keeps your library.
          </EmptyState>
        )}
      </PanelBody>
    </Panel>
  );
}

const onOffOptions = [
  { value: "off", label: "Off" },
  { value: "on", label: "On" },
] as const;

const switches = [
  {
    key: "read",
    control: "agent-read",
    title: "Let AI tools read your library",
    description:
      "They can search it and open items. What they read goes to whoever runs that AI app.",
  },
  {
    key: "save",
    control: "agent-save",
    title: "Let AI tools save to your library",
    description: "They can add links, notes, quotes and files. They can't edit or delete.",
  },
] as const;

function AgentControls() {
  const queryClient = useQueryClient();
  const access = useQuery({
    queryKey: agentAccessKey,
    queryFn: async () => (await libraryClient()).agentAccess({}),
  });
  const change = useMutation({
    mutationFn: async (next: AgentAccess) => (await libraryClient()).setAgentAccess(next),
    onSuccess: (next) => queryClient.setQueryData(agentAccessKey, next),
    onError: () => queryClient.invalidateQueries({ queryKey: agentAccessKey }),
  });
  const setup = useQuery({ queryKey: agentSetupKey, queryFn: () => desktop!.agents.setup() });
  const rust = useQuery({ queryKey: rustServiceKey, queryFn: () => desktop!.rustService.state() });
  const state = access.data;

  return (
    <>
      {rust.data?.enabled && (
        <p role="alert" {...stylex.props(styles.failed, styles.warning)}>
          AI tools can’t reach your library while the Rust background service is on. Turn it off
          under General.
        </p>
      )}
      <Section label="Access">
        {switches.map(({ key, control, title, description }) => (
          <CardRow
            key={key}
            title={title}
            description={description}
            action={
              <SegmentedControl
                name={control}
                control={control}
                label={title}
                options={onOffOptions}
                value={state?.[key] ? "on" : "off"}
                disabled={!state || change.isPending}
                onChange={(value) => state && change.mutate({ ...state, [key]: value === "on" })}
                style={[inset.capsule, inset.onCard, styles.segmented]}
              />
            }
          />
        ))}
      </Section>
      {(access.isError || change.isError) && (
        <p role="alert" {...stylex.props(styles.failed)}>
          {change.isError ? "Couldn’t change this. Try again." : "Couldn’t read this setting."}
        </p>
      )}
      <Connect readOff={state?.read === false} />
      {setup.data && <McpConfig setup={setup.data} />}
    </>
  );
}

// A `mono` logo is one colour, drawn in the text colour so it shows in every theme.
const apps: { id: AiApp; control: ControlId; name: string; icon: string; mono?: boolean }[] = [
  { id: "claude", control: "connect-claude", name: "Claude", icon: claudeIcon },
  { id: "claude-code", control: "connect-claude-code", name: "Claude Code", icon: claudeCodeIcon },
  {
    id: "codex",
    control: "connect-codex",
    name: "ChatGPT and Codex",
    icon: openAiIcon,
    mono: true,
  },
  { id: "antigravity", control: "connect-antigravity", name: "Antigravity", icon: antigravityIcon },
  { id: "grok", control: "connect-grok", name: "Grok Build", icon: grokIcon, mono: true },
  { id: "cursor", control: "connect-cursor", name: "Cursor", icon: cursorIcon, mono: true },
  { id: "vscode", control: "connect-vscode", name: "VS Code", icon: vsCodeIcon },
  {
    id: "lmstudio",
    control: "connect-lmstudio",
    name: "LM Studio",
    icon: lmStudioIcon,
    mono: true,
  },
];

function outcome(name: string, result: AiConnection) {
  switch (result) {
    case "added":
      return { text: `Added to ${name}. Restart it to see inkling.`, failed: false };
    case "removed":
      return { text: `Removed from ${name}. Restart it to finish.`, failed: false };
    case "opened":
      return { text: `Confirm in ${name} to finish.`, failed: false };
    case "copied":
      return { text: "Command copied. Run it in a terminal to finish.", failed: false };
    case "missing":
      return { text: `Couldn’t find ${name} on this computer.`, failed: true };
    case "unreadable":
      return {
        text: `Couldn’t read ${name}’s settings, so nothing changed. Change them in ${name}.`,
        failed: true,
      };
  }
}

function Notice({ notice }: { notice: { text: string; failed: boolean } | null }) {
  return (
    notice && (
      <p
        role={notice.failed ? "alert" : "status"}
        {...stylex.props(notice.failed ? styles.failed : settingsText.status, styles.notice)}
      >
        {notice.text}
      </p>
    )
  );
}

function Connect({ readOff }: { readOff: boolean }) {
  const queryClient = useQueryClient();
  const connected = useQuery({ queryKey: aiAppsKey, queryFn: () => desktop!.agents.connected() });
  const change = useMutation({
    mutationFn: ({ app, on }: { app: (typeof apps)[number]; on: boolean }) =>
      desktop!.agents.set(app.id, on),
    onSettled: () => queryClient.invalidateQueries({ queryKey: aiAppsKey }),
  });
  // An install link is confirmed in the other app, so its switch turns on when the user is back.
  const { refetch } = connected;
  useEffect(() => {
    const again = () => void refetch();
    window.addEventListener("focus", again);
    return () => window.removeEventListener("focus", again);
  }, [refetch]);

  const toggle = async (app: (typeof apps)[number]) => {
    const on = !connected.data?.includes(app.id);
    const sure =
      on ||
      (await confirm({
        message: `Remove inkling from ${app.name}?`,
        detail: `${app.name} won’t be able to search or save to your library.`,
        confirmLabel: "Remove",
        destructive: true,
      }));
    if (sure) change.mutate({ app, on });
  };

  const { variables: last, data: result } = change;
  const notice = change.isError
    ? { text: `Couldn’t change ${change.variables.app.name}. Try again.`, failed: true }
    : last && result
      ? outcome(last.app.name, result)
      : null;
  const added = last?.on && (result === "added" || result === "opened" || result === "copied");

  return (
    <>
      <Section label="Connect" bare>
        <div {...stylex.props(styles.apps)}>
          {apps.map((app) => {
            const on = connected.data?.includes(app.id) ?? false;
            return (
              <Button
                key={app.id}
                variant="outline"
                role="switch"
                aria-checked={on}
                data-control={app.control}
                disabled={!connected.data || change.isPending}
                onClick={() => void toggle(app)}
                style={styles.app}
                icon={
                  app.mono ? (
                    <span
                      aria-hidden="true"
                      {...stylex.props(styles.logo, styles.mono(`url("${app.icon}")`))}
                    />
                  ) : (
                    <img src={app.icon} alt="" {...stylex.props(styles.logo)} />
                  )
                }
              >
                <span {...stylex.props(styles.name)}>{app.name}</span>
                <span aria-hidden="true" {...stylex.props(styles.track, on && styles.trackOn)}>
                  <span {...stylex.props(styles.knob, on && styles.knobOn)} />
                </span>
              </Button>
            );
          })}
        </div>
      </Section>
      <Notice notice={notice} />
      {added && readOff && (
        <p {...stylex.props(settingsText.status)}>Turn on reading above so it can search.</p>
      )}
    </>
  );
}

function McpConfig({ setup }: { setup: AgentSetup }) {
  const [notice, setNotice] = useState<{ text: string; failed: boolean } | null>(null);
  const { command, args, env } = setup;
  const config = JSON.stringify({ mcpServers: { inkling: { command, args, env } } }, null, 2);
  const copy = () =>
    navigator.clipboard.writeText(config).then(
      () => setNotice({ text: "Config copied.", failed: false }),
      () => setNotice({ text: "Could not copy it.", failed: true }),
    );

  return (
    <>
      <Section label="MCP config">
        <CardRow
          title="Any other app"
          description="Add this to the app’s MCP settings."
          action={
            <ActionButton
              icon={CopyIcon}
              data-control="copy-mcp-config"
              onClick={() => void copy()}
            >
              Copy
            </ActionButton>
          }
        >
          <pre {...stylex.props(styles.code)}>{config}</pre>
        </CardRow>
      </Section>
      <Notice notice={notice} />
    </>
  );
}

const styles = stylex.create({
  segmented: { flexShrink: 0 },
  apps: {
    display: "grid",
    gridTemplateColumns: "repeat(auto-fill, minmax(240px, 1fr))",
    gap: space.s2,
  },
  notice: { marginTop: space.s2 },
  warning: { marginBottom: space.s4 },
  app: {
    justifyContent: "flex-start",
    gap: space.s3,
    height: "44px",
    paddingInline: space.s3,
    borderRadius: radius.control,
    borderColor: color.border,
    backgroundColor: { default: color.surface, ":hover": color.hover },
  },
  logo: { width: "18px", height: "18px", flexShrink: 0 },
  mono: (image: string) => ({
    backgroundColor: color.ink,
    maskImage: image,
    maskSize: "contain",
    maskRepeat: "no-repeat",
    maskPosition: "center",
  }),
  name: { flex: "1 1 auto", textAlign: "left" },
  track: {
    display: "inline-flex",
    flexShrink: 0,
    width: "30px",
    height: "18px",
    padding: "2px",
    boxSizing: "border-box",
    borderRadius: "9px",
    backgroundColor: color.borderStrong,
    transitionProperty: "background-color",
    transitionDuration: motion.micro,
  },
  trackOn: { backgroundColor: color.accent },
  knob: {
    width: "14px",
    height: "14px",
    borderRadius: "50%",
    backgroundColor: color.onAccent,
    transitionProperty: "transform",
    transitionDuration: motion.micro,
  },
  knobOn: { transform: "translateX(12px)" },
  code: {
    margin: 0,
    marginTop: space.s2,
    maxWidth: "100%",
    whiteSpace: "pre-wrap",
    overflowWrap: "anywhere",
    userSelect: "text",
    fontFamily: font.mono,
    fontSize: text.sm,
    lineHeight: "18px",
    color: color.muted,
  },
  failed: {
    margin: 0,
    fontFamily: font.body,
    fontSize: text.md,
    lineHeight: "19px",
    color: color.danger,
  },
});
