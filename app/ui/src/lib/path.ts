/** Shortens the home folder to "~": "/home/you/code" → "~/code". Other paths stay as they are. */
export function shortPath(path: string, home: string | null): string {
  const base = home?.replace(/[\\/]+$/, "");
  if (!base || !path.startsWith(base)) return path;
  const rest = path.slice(base.length);
  return rest === "" || /^[\\/]/.test(rest) ? `~${rest}` : path;
}

/** Last path segment, used as the default project name. */
export function folderName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? "";
}
