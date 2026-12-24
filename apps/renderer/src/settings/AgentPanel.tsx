import { CodeIcon, CopyIcon } from "@inkling/ui/icons";
import type { AgentSetup, AiApp, AiConnection } from "@inkling/contracts/desktop";
import type { ControlId } from "@inkling/contracts/controls";
import type { AgentAccess } from "@inkling/contracts/agent";
import * as stylex from "@stylexjs/stylex";
import { color, font, radius, space, text } from "@inkling/ui/tokens.stylex";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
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
  const state = access.data;

  return (
    <>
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

const apps: { id: AiApp; control: ControlId; name: string }[] = [
  { id: "claude", control: "connect-claude", name: "Claude" },
  { id: "claude-code", control: "connect-claude-code", name: "Claude Code" },
  { id: "codex", control: "connect-codex", name: "ChatGPT and Codex" },
  { id: "antigravity", control: "connect-antigravity", name: "Antigravity" },
  { id: "grok", control: "connect-grok", name: "Grok Build" },
  { id: "cursor", control: "connect-cursor", name: "Cursor" },
  { id: "vscode", control: "connect-vscode", name: "VS Code" },
  { id: "lmstudio", control: "connect-lmstudio", name: "LM Studio" },
];

function outcome(name: string, result: AiConnection) {
  switch (result) {
    case "added":
      return { text: `Added to ${name}. Restart it to see inkling.`, failed: false };
    case "opened":
      return { text: `Confirm in ${name} to finish.`, failed: false };
    case "copied":
      return { text: `Command copied. Run it in a terminal to add ${name}.`, failed: false };
    case "missing":
      return { text: `Couldn’t find ${name} on this computer.`, failed: true };
    case "unreadable":
      return {
        text: `Couldn’t read ${name}’s settings, so nothing changed. Use the config below.`,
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
  const connect = useMutation({
    mutationFn: ({ id }: (typeof apps)[number]) => desktop!.agents.connect(id),
  });
  const { variables: chosen, data: result } = connect;
  const done = result === "added" || result === "opened" || result === "copied";
  const notice = connect.isError
    ? { text: `Couldn’t connect ${connect.variables.name}. Try again.`, failed: true }
    : chosen && result
      ? outcome(chosen.name, result)
      : null;

  return (
    <>
      <Section label="Connect">
        <div {...stylex.props(styles.apps)}>
          {apps.map((app) => (
            <Button
              key={app.id}
              variant="outline"
              data-control={app.control}
              disabled={connect.isPending}
              onClick={() => connect.mutate(app)}
              style={styles.app}
            >
              {app.name}
            </Button>
          ))}
        </div>
      </Section>
      <Notice notice={notice} />
      {done && readOff && (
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
    gridTemplateColumns: "repeat(auto-fill, minmax(140px, 1fr))",
    gap: space.s2,
    padding: space.s4,
  },
  notice: { marginTop: space.s2 },
  app: {
    borderRadius: radius.control,
    borderColor: color.borderStrong,
    backgroundColor: { default: color.raised, ":hover": color.hover },
  },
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
