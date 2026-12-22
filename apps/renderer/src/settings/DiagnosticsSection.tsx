import type { DesktopBridge } from "@inkling/contracts/desktop";
import { CopyIcon, FolderIcon, MinusIcon, PlusIcon, SearchIcon } from "@inkling/ui/icons";
import * as stylex from "@stylexjs/stylex";
import { space } from "@inkling/ui/tokens.stylex";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { ActionButton, CardRow, Section } from "./parts.tsx";

type Diagnostics = DesktopBridge["diagnostics"];

/** Where a problem with inkling is looked into: by the user's own agent, or in the log. */
export function DiagnosticsSection({ diagnostics }: { diagnostics: Diagnostics }) {
  return (
    <Section label="Diagnostics">
      <TriageRow diagnostics={diagnostics} />
      <CommandRow diagnostics={diagnostics} />
      <LogRow diagnostics={diagnostics} />
    </Section>
  );
}

function TriageRow({ diagnostics }: { diagnostics: Diagnostics }) {
  const [notice, setNotice] = useState<string | null>(null);
  return (
    <CardRow
      title="Something not working?"
      description={
        <span role="status">
          {notice ??
            "Let your own coding agent find out why, then fix it or report it. It reads the log, never your library, and posts nothing without your yes."}
        </span>
      }
      action={
        <ActionButton
          icon={SearchIcon}
          data-control="start-triage"
          onClick={() =>
            void diagnostics.triage().then(
              () => setNotice("Triage is open in a terminal window."),
              () => setNotice("Could not open a terminal. Run “inkling triage” in one yourself."),
            )
          }
        >
          Start triage
        </ActionButton>
      }
    />
  );
}

/** Shown only where the app can put its command on the PATH, which is on Windows. */
function CommandRow({ diagnostics }: { diagnostics: Diagnostics }) {
  const queryKey = ["terminal-command"];
  const queryClient = useQueryClient();
  const added = useQuery({ queryKey, queryFn: () => diagnostics.terminalCommand() }).data;
  const change = useMutation({
    mutationFn: (on: boolean) => diagnostics.setTerminalCommand(on),
    onSuccess: (on) => queryClient.setQueryData(queryKey, on),
  });
  if (added === undefined || added === null) return null;
  return (
    <CardRow
      title="Terminal command"
      description={
        <span role="status">
          {change.isError
            ? "Could not change your PATH."
            : added
              ? "“inkling triage” works in any new terminal, even when inkling won’t open."
              : "Run “inkling triage” from any terminal, even when inkling won’t open."}
        </span>
      }
      action={
        <ActionButton
          icon={added ? MinusIcon : PlusIcon}
          data-control="terminal-command"
          disabled={change.isPending}
          onClick={() => change.mutate(!added)}
        >
          {added ? "Remove" : "Add"}
        </ActionButton>
      }
    />
  );
}

function LogRow({ diagnostics }: { diagnostics: Diagnostics }) {
  const [notice, setNotice] = useState<string | null>(null);
  const copy = () =>
    diagnostics
      .report()
      .then((report) => navigator.clipboard.writeText(report))
      .then(
        () => setNotice("Report copied. Paste it wherever you want to send it."),
        () => setNotice("Could not copy the report."),
      );
  return (
    <CardRow
      title="Log"
      description={
        <span role="status">
          {notice ??
            "What inkling did and what went wrong, kept only on this computer. Nothing you saved or searched for is in it."}
        </span>
      }
      action={
        <div {...stylex.props(styles.actions)}>
          <ActionButton icon={CopyIcon} data-control="copy-report" onClick={() => void copy()}>
            Copy report
          </ActionButton>
          <ActionButton
            icon={FolderIcon}
            data-control="show-log-folder"
            onClick={() =>
              void diagnostics.showFolder().catch(() => setNotice("Could not open the log folder."))
            }
          >
            Show folder
          </ActionButton>
        </div>
      }
    />
  );
}

const styles = stylex.create({
  actions: { display: "flex", flexWrap: "wrap", gap: space.s2 },
});
