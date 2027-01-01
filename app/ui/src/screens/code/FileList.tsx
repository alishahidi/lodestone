import { useId, useMemo, useState } from "react";
import type { ChangedFile } from "@/bindings";
import { Icon } from "@/components/Icon";
import { cn } from "@/lib/cn";
import { nameOf, treeOf, type Folder } from "@/lib/fileTree";
import { plural } from "@/lib/format";
import type { FilePatch } from "@/lib/patch";

/** So many rows are drawn without asking. */
const MOST = 500;
/** With more files than this, folders are closed until somebody opens them. */
const MANY = 60;

/** The sign of a file, and the word for who does not know the sign. */
export const kindOf = (f: ChangedFile): [string, string] => (f.is_repository ? ["R", "a repository of its own"] : f.is_new ? ["A", "new"] : f.is_deleted ? ["D", "deleted"] : ["M", "changed"]);

interface Rows {
  changed: Map<string, ChangedFile>;
  patches: Map<string, FilePatch>;
  at: string | null;
  isTicked: (path: string) => boolean;
  onTick: (paths: string[], on: boolean) => void;
  onOpen: (path: string) => void;
  /** Files that were looked at as they are now. */
  isSeen: (path: string) => boolean;
  /** How many notes wait at a file. */
  notesOf: (path: string) => number;
}

function FileRow({ path, depth, isList, rows }: { path: string; depth: number; isList: boolean; rows: Rows }) {
  const file = rows.changed.get(path);
  const patch = rows.patches.get(path);
  const [sign, word] = file ? kindOf(file) : ["", ""];
  const notes = rows.notesOf(path);
  const name = nameOf(path);
  const isOpen = rows.at === path;
  const why = useId();
  return (
    <li className={cn("filerow", isOpen && "on")} style={{ paddingLeft: 12 + depth * 14 }}>
      {file ? (
        <label className="ck shrink-0">
          <input type="checkbox" aria-label={`Commit ${path}`} aria-describedby={file.may_hold_secrets ? why : undefined} checked={rows.isTicked(path)} disabled={file.is_repository} onChange={(e) => rows.onTick([path], e.target.checked)} />
        </label>
      ) : (
        <span className="w-4 shrink-0" />
      )}
      <button type="button" aria-current={isOpen} title={path} onClick={() => rows.onOpen(path)}>
        <span dir="ltr" className={cn("min-w-0 flex-1 truncate", rows.isSeen(path) && "text-fg2")}>
          {name}
          {isList && path !== name && <span className="text-xs text-fg2">{`  ${path.slice(0, -name.length - 1)}`}</span>}
          {file?.may_hold_secrets && <span id={why} className="block truncate text-xs text-human">May hold secrets</span>}
        </span>
        {rows.isSeen(path) && <Icon name="eye" label="you looked at it" className="text-done" />}
        {notes > 0 && <Icon name="note" label={plural(notes, "note")} className="text-human" />}
        {patch && <span className="shrink-0 text-xs text-fg2">{`+${patch.added} -${patch.removed}`}</span>}
        {file && <abbr title={word} className={cn("w-3 shrink-0 text-center text-xs font-bold no-underline", sign === "A" ? "text-done" : sign === "D" ? "text-failed" : "text-human")}>{sign}</abbr>}
      </button>
    </li>
  );
}

const within = (folder: Folder): string[] => [...folder.folders.flatMap(within), ...folder.files];

function FolderRows({ folder, depth, rows, isOpenOf, onToggle }: { folder: Folder; depth: number; rows: Rows; isOpenOf: (path: string, depth: number) => boolean; onToggle: (path: string, open: boolean) => void }) {
  return (
    <>
      {folder.folders.map((one) => {
        const open = isOpenOf(one.path, depth);
        const mine = within(one).filter((p) => rows.changed.has(p) && !rows.changed.get(p)!.is_repository);
        // One that may hold secrets is ticked by itself and never with its folder, but the folder can take its tick away.
        const plain = mine.filter((p) => !rows.changed.get(p)!.may_hold_secrets);
        const on = mine.filter(rows.isTicked).length;
        const isOn = plain.every(rows.isTicked);
        return (
          <li key={one.path}>
            <div className="filerow" style={{ paddingLeft: 12 + depth * 14 }}>
              {plain.length > 0 ? (
                <label className="ck shrink-0">
                  <input
                    type="checkbox"
                    aria-label={`Commit all in ${one.path}`}
                    checked={on === mine.length}
                    ref={(el) => void (el && (el.indeterminate = on > 0 && on < mine.length))}
                    onChange={() => rows.onTick(isOn ? mine : plain, !isOn)}
                  />
                </label>
              ) : (
                <span className="w-4 shrink-0" />
              )}
              <button type="button" aria-expanded={open} title={one.path} onClick={() => onToggle(one.path, !open)}>
                <Icon name={open ? "chevd" : "chev"} />
                <span dir="ltr" className="min-w-0 flex-1 truncate text-fg2">{one.name}</span>
                {mine.length > 0 && <span className="shrink-0 text-xs text-fg2">{mine.length}</span>}
              </button>
            </div>
            {open && <ul><FolderRows folder={one} depth={depth + 1} rows={rows} isOpenOf={isOpenOf} onToggle={onToggle} /></ul>}
          </li>
        );
      })}
      {folder.files.map((path) => <FileRow key={path} path={path} depth={depth} isList={false} rows={rows} />)}
    </>
  );
}

/** Files as folders or as a list. A word finds them by any part of their path. */
export function FileList({ paths, find, isList, label, rows }: { paths: string[]; find: string; isList: boolean; label: string; rows: Rows }) {
  const [toggled, setToggled] = useState<Record<string, boolean>>({});
  const [isWhole, setWhole] = useState(false);
  const words = find.trim().toLowerCase();
  const found = useMemo(() => (words ? paths.filter((p) => p.toLowerCase().includes(words)) : paths), [paths, words]);
  // A long result is a list, so that not every folder of a large project opens at once.
  const asList = isList || (words !== "" && found.length > MOST);
  const tree = useMemo(() => (asList ? null : treeOf(found)), [asList, found]);
  if (found.length === 0) return <p className="p-3 text-fg2">{words ? "No file has this name." : "There is no file."}</p>;
  // The way to the open file is open too.
  const isOpenOf = (path: string, depth: number) => toggled[path] ?? (words !== "" || found.length <= MANY || (depth === 0 && found.length <= MANY * 10) || Boolean(rows.at?.startsWith(`${path}/`)));
  const shown = isWhole ? found : found.slice(0, MOST);
  return (
    <>
      <ul aria-label={label}>
        {tree ? (
          <FolderRows folder={tree} depth={0} rows={rows} isOpenOf={isOpenOf} onToggle={(path, open) => setToggled({ ...toggled, [path]: open })} />
        ) : (
          shown.map((path) => <FileRow key={path} path={path} depth={0} isList rows={rows} />)
        )}
      </ul>
      {!tree && shown.length < found.length && <button type="button" className="lk px-3 py-2" onClick={() => setWhole(true)}>{`Show ${found.length - shown.length} more`}</button>}
    </>
  );
}
