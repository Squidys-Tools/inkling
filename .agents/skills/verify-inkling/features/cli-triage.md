# CLI triage

`inkling-command triage` prepares a private support session and can hand it to a coding agent already installed on the user's own account. It is a diagnostic workflow, not library AI access, and it does not use the AI read/save gates.

Triage runs before the CLI opens or creates the library database. It writes a new folder in the system temporary directory, outside the library. The folder holds `PLAYBOOK.md`, `context.md`, and a `logs` directory; only `inkling.log*` files are copied there. `context.md` records the app version, operating system, database size, migration count, SQLite integrity result, item counts by kind, Trash count, and job counts. It does not include item titles, notes, links, or file contents. The playbook tells the agent never to open the library except its logs, never to change anything without a yes, and never to post anything without showing the exact text first.

`--agent` accepts `claude`, `codex`, or `antigravity`; `--model` accepts a bounded model name without spaces or a leading dash. If no coding agent is installed, triage prints the manual folder path and prompt. When no agent is chosen in a noninteractive terminal, it also prints manual instructions instead of guessing. When the user chooses or names an installed agent, triage explains what the agent will read, then starts that agent in the session folder with `Read PLAYBOOK.md in this folder and follow it.` It removes `INKLING_LIBRARY_DIR` from the child environment. Inkling itself sends nothing anywhere.

## User path

- `inkling-command --library <path> triage` for an interactive choice.
- `inkling-command --library <path> triage --agent claude|codex|antigravity [--model <model>]` to choose directly.

## Prove it live

Use a scratch library and a controlled temporary directory. Do not run this against the person's real library, and do not let verification launch a real coding agent.

1. Build the CLI with `cargo build -p inkling-cli`.
2. Choose a scratch library path that does not exist. Make empty scratch folders for a fake `PATH` folder with no agent executable and a temporary parent. On Windows, run `target/debug/inkling-command.exe`; elsewhere, run `target/debug/inkling-command`.
3. Run triage with `PATH` pointing at the empty folder and the temporary-directory variable pointing at the scratch parent. Use `TEMP` and `TMP` on Windows, `TMPDIR` on Unix:

   ```sh
   PATH=<empty-dir> TEMP=<scratch-tmp> TMP=<scratch-tmp> target/debug/inkling-command --library <scratch-library> triage
   ```

4. Inspect the output for the manual instructions. Inspect the new `inkling-triage-*` folder: `PLAYBOOK.md`, `context.md`, and `logs/` exist, `context.md` says there is no library database, and the scratch library folder was not created.
5. Repeat with a scratch library that has only a log file when changing log copying. Check that `inkling.log*` files are copied and unrelated files are not.
6. Do not select a real agent in automated proof. The positive handoff starts another program and can send what it reads to that agent's provider, so it stays a machine-level user action.

## Automated coverage

- `cargo test -p inkling-cli`: unit tests prove the session folder contains the guide, copied logs, and counts but no saved item text, and that triage does not create a missing library. The same command also runs the CLI integration tests. The executable-bit and model-name validation test is Unix-only.
- There is no dedicated current test for the interactive agent chooser or the positive child-process handoff; say so when changing them.

## Left out

Agent-specific command-line behavior, provider transmission, terminal interaction, issue creation, and real log diagnosis belong to the installed coding agent. Verification proves the session folder, privacy boundary, fallback output, and handoff setup only.
