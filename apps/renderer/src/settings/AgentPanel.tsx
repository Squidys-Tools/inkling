import { CodeIcon, CopyIcon } from "@inkling/ui/icons";
import type { AgentSetup } from "@inkling/contracts/desktop";
import type { AgentAccess } from "@inkling/contracts/agent";
import * as stylex from "@stylexjs/stylex";
import { color, font, space, text } from "@inkling/ui/tokens.stylex";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { SegmentedControl } from "@inkling/ui";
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
      {setup.data && <Connect setup={setup.data} />}
    </>
  );
}

// Quoted for the shell the user pastes into: the paths hold spaces on most computers.
const quoted = (value: string) =>
  /^[\w./:=\\-]+$/u.test(value) ? value : `"${value.replaceAll('"', '\\"')}"`;

function setupLines({ command, args, env, terminal }: AgentSetup) {
  const variables = Object.entries(env)
    .map(([name, value]) => `--env ${name}=${value} `)
    .join("");
  return {
    // Claude Code reads a name right after `--env` as another variable, so an option sits between.
    claudeCode: `claude mcp add ${variables}--transport stdio inkling -- ${[command, ...args].map(quoted).join(" ")}`,
    config: JSON.stringify({ mcpServers: { inkling: { command, args, env } } }, null, 2),
    terminal: `${quoted(terminal)} search <words>`,
  };
}

function Connect({ setup }: { setup: AgentSetup }) {
  const [notice, setNotice] = useState<{ text: string; failed: boolean } | null>(null);
  const lines = setupLines(setup);
  const copy = (value: string, what: string) =>
    navigator.clipboard.writeText(value).then(
      () => setNotice({ text: `${what} copied.`, failed: false }),
      () => setNotice({ text: "Could not copy it.", failed: true }),
    );
  const rows = [
    {
      title: "Claude Code",
      description: "Run this once in a terminal.",
      value: lines.claudeCode,
      control: "copy-claude-code-setup",
      what: "Command",
    },
    {
      title: "Other AI apps",
      description: "Add this to the app's MCP settings.",
      value: lines.config,
      control: "copy-mcp-config",
      what: "Settings",
    },
    {
      title: "Terminal",
      description: "Search, list, open and save from the command line.",
      value: lines.terminal,
      control: "copy-terminal-command",
      what: "Command",
    },
  ] as const;

  return (
    <>
      <Section label="Connect">
        {rows.map(({ title, description, value, control, what }) => (
          <CardRow
            key={control}
            title={title}
            description={description}
            action={
              <ActionButton
                icon={CopyIcon}
                data-control={control}
                onClick={() => void copy(value, what)}
              >
                Copy
              </ActionButton>
            }
          >
            <pre {...stylex.props(styles.code)}>{value}</pre>
          </CardRow>
        ))}
      </Section>
      {notice && (
        <p
          role={notice.failed ? "alert" : "status"}
          {...stylex.props(notice.failed ? styles.failed : settingsText.status)}
        >
          {notice.text}
        </p>
      )}
    </>
  );
}

const styles = stylex.create({
  segmented: { flexShrink: 0 },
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
