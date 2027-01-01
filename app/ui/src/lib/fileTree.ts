/** A folder with what is in it. A folder with nothing but one folder is named together with it. */
export interface Folder {
  /** Its path from the project on. */
  path: string;
  name: string;
  folders: Folder[];
  files: string[];
}

export function treeOf(paths: string[]): Folder {
  const root: Folder = { path: "", name: "", folders: [], files: [] };
  const known = new Map<string, Folder>([["", root]]);
  const folder = (path: string): Folder => {
    const there = known.get(path);
    if (there) return there;
    const cut = path.lastIndexOf("/");
    const made: Folder = { path, name: path.slice(cut + 1), folders: [], files: [] };
    known.set(path, made);
    folder(cut < 0 ? "" : path.slice(0, cut)).folders.push(made);
    return made;
  };
  for (const path of [...paths].sort()) folder(path.includes("/") ? path.slice(0, path.lastIndexOf("/")) : "").files.push(path);
  const join = (one: Folder): Folder => {
    let at = one;
    let name = one.name;
    while (at !== root && at.files.length === 0 && at.folders.length === 1) {
      at = at.folders[0]!;
      name += `/${at.name}`;
    }
    return { ...at, name, folders: at.folders.map(join) };
  };
  return join(root);
}

/** The last part of a path. */
export const nameOf = (path: string) => path.slice(path.lastIndexOf("/") + 1);
