import { Button } from "@inkling/ui";
import { color, font, space, text } from "@inkling/ui/tokens.stylex";
import * as stylex from "@stylexjs/stylex";
import { useQuery } from "@tanstack/react-query";
import { useHotkey } from "@tanstack/react-hotkeys";
import { desktop } from "../desktop.ts";
import { libraryQuery } from "../queryClient.ts";
import { WaysToSave } from "./WaysToSave.tsx";

// The folder that holds the database and its assets, in the computer's own spelling.
const folderOf = (databasePath: string) => databasePath.replace(/[\\/][^\\/]*$/u, "");

/** Where the library lives: the real folder in the app, which a browser has no business showing. */
function useLibraryFolder() {
  const status = useQuery({
    ...libraryQuery(["status"], (client) => client.status({})),
    enabled: desktop !== undefined,
  });
  return status.data ? folderOf(status.data.databasePath) : null;
}

/**
 * The one first-run screen: how to save, where the library lives, and a choice
 * between an empty library and a few samples to search.
 */
export function Welcome({
  onStartEmpty,
  onAddSamples,
}: {
  onStartEmpty: () => void;
  onAddSamples: () => void;
}) {
  const folder = useLibraryFolder();
  useHotkey("Escape", onStartEmpty);
  return (
    <section aria-labelledby="welcome-title" {...stylex.props(styles.page)}>
      <div {...stylex.props(styles.column)}>
        <h1 id="welcome-title" {...stylex.props(styles.title)}>
          Welcome to inkling
        </h1>
        <p {...stylex.props(styles.lead)}>
          Keep anything worth keeping, then find it again by describing it.
        </p>
        <WaysToSave style={styles.ways} />
        <p {...stylex.props(styles.local)}>
          Your library is a folder on this computer
          {folder ? (
            <>
              , <span {...stylex.props(styles.path)}>{folder}</span>
            </>
          ) : null}
          . There is no account, and nothing you save is uploaded.
        </p>
        <div {...stylex.props(styles.actions)}>
          <Button variant="primary" data-control="welcome-add-samples" onClick={onAddSamples}>
            Add a few samples
          </Button>
          <Button variant="outline" data-control="welcome-start-empty" onClick={onStartEmpty}>
            Start empty
          </Button>
        </div>
        <p {...stylex.props(styles.note)}>
          The samples are a few pictures and short texts to try search on. Remove samples, at the
          top of your library, takes them all out again.
        </p>
      </div>
    </section>
  );
}

const styles = stylex.create({
  page: {
    position: "absolute",
    inset: 0,
    display: "grid",
    placeItems: "center",
    overflowY: "auto",
    paddingBlock: space.s12,
    paddingInline: space.s8,
    boxSizing: "border-box",
    backgroundColor: color.surface,
  },
  column: { width: "100%", maxWidth: "480px" },
  title: {
    margin: 0,
    fontFamily: font.display,
    fontSize: "28px",
    lineHeight: "34px",
    fontWeight: 600,
    letterSpacing: "-0.02em",
    color: color.ink,
  },
  lead: {
    marginTop: space.s2,
    marginBottom: 0,
    fontFamily: font.body,
    fontSize: text.lg,
    lineHeight: "22px",
    color: color.muted,
  },
  ways: { marginTop: space.s8 },
  local: {
    marginTop: space.s8,
    marginBottom: 0,
    fontFamily: font.body,
    fontSize: text.md,
    lineHeight: "20px",
    color: color.muted,
  },
  path: {
    fontFamily: font.mono,
    fontSize: text.sm,
    color: color.inkSoft,
    overflowWrap: "anywhere",
  },
  actions: { display: "flex", flexWrap: "wrap", gap: space.s3, marginTop: space.s8 },
  note: {
    marginTop: space.s3,
    marginBottom: 0,
    fontFamily: font.body,
    fontSize: text.sm,
    lineHeight: "18px",
    color: color.faint,
  },
});
