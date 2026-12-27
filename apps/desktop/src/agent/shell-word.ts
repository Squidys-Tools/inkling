/** One argument as typed into this computer's shell, so a path or a name arrives as it is. */
export function shellWord(value: string, platform: NodeJS.Platform = process.platform) {
  const windows = platform === "win32";
  // A backslash is a path on Windows, and an escape elsewhere.
  if ((windows ? /^[\w./:=\\-]+$/u : /^[\w./:=-]+$/u).test(value)) return value;
  // sh takes everything between single quotes literally.
  if (!windows) return `'${value.replaceAll("'", "'\\''")}'`;
  // Command Prompt knows only double quotes. A value that PowerShell would change inside them,
  // or that holds one, gets PowerShell's literal quotes.
  return /[$`"]/u.test(value) ? `'${value.replaceAll("'", "''")}'` : `"${value}"`;
}
