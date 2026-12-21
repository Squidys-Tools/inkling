import type { DesktopBridge } from "@inkling/contracts/desktop";
import { CopyIcon, FolderIcon } from "@inkling/ui/icons";
import * as stylex from "@stylexjs/stylex";
import { space } from "@inkling/ui/tokens.stylex";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { formatLaunch } from "./format.ts";
import { ActionButton, CardRow, Section, settingsText } from "./parts.tsx";

/** Where a slow launch or a problem can be read, and copied to send to someone. */
export function DiagnosticsSection({ diagnostics }: { diagnostics: DesktopBridge["diagnostics"] }) {
  const launch = useQuery({ queryKey: ["launch-times"], queryFn: () => diagnostics.launch() }).data;
  const [notice, setNotice] = useState<string | null>(null);
  const copy = () =>
    diagnostics
      .report()
      .then((report) => navigator.clipboard.writeText(report))
      .then(
        () => setNotice("Report copied. Paste it wherever you want to send it."),
        () => setNotice("Could not copy the report."),
      );
  const times = launch && formatLaunch(launch);
  return (
    <Section label="Diagnostics">
      {times && <CardRow title={times.title} description={times.parts} />}
      <CardRow
        title="Log"
        description="Launch times and errors, kept only on this computer. Nothing you saved or searched for is in it."
        action={
          <div {...stylex.props(styles.actions)}>
            <ActionButton icon={CopyIcon} data-control="copy-report" onClick={() => void copy()}>
              Copy report
            </ActionButton>
            <ActionButton
              icon={FolderIcon}
              data-control="show-log-folder"
              onClick={() =>
                void diagnostics
                  .showFolder()
                  .catch(() => setNotice("Could not open the log folder."))
              }
            >
              Show folder
            </ActionButton>
          </div>
        }
      >
        {notice && (
          <p role="status" {...stylex.props(settingsText.hint)}>
            {notice}
          </p>
        )}
      </CardRow>
    </Section>
  );
}

const styles = stylex.create({
  actions: { display: "flex", flexWrap: "wrap", gap: space.s2 },
});
