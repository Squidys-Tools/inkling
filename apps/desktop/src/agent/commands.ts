/** The terminal commands that ask the library, which `apps/library-service/src/command` answers.
 * `build/bin/inkling.cmd` names them too. */
const agentCommands = new Set(["search", "list", "get", "file", "spaces", "add", "mcp"]);

export const isAgentCommand = (word: string | undefined) => agentCommands.has(word ?? "");

/** Every word that makes inkling a terminal command instead of opening the app. */
export const isTerminalCommand = (word: string | undefined) =>
  word === "triage" || isAgentCommand(word);
