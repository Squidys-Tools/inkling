import type { DesktopBridge } from "@inkling/contracts/desktop";
import { CopyIcon, FolderIcon } from "@inkling/ui/icons";
import * as stylex from "@stylexjs/stylex";
import { space } from "@inkling/ui/tokens.stylex";
import { useState } from "react";
import { ActionButton, CardRow, Section } from "./parts.tsx";

/** Where a problem can be read, and copied to send to someone. */
export function DiagnosticsSection({ diagnostics }: { diagnostics: DesktopBridge["diagnostics"] }) {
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
    <Section label="Diagnostics">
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
                void diagnostics
                  .showFolder()
                  .catch(() => setNotice("Could not open the log folder."))
              }
            >
              Show folder
            </ActionButton>
          </div>
        }
      />
    </Section>
  );
}

const styles = stylex.create({
  actions: { display: "flex", flexWrap: "wrap", gap: space.s2 },
});
