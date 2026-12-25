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
      {setup.data && <McpConfig setup={setup.data} />}
    </>
  );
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
          title="Your AI app"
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
  notice: { marginTop: space.s2 },
  warning: { marginBottom: space.s4 },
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
