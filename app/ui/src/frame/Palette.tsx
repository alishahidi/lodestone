import * as D from "@radix-ui/react-dialog";
import { useDeferredValue, useEffect, useId, useMemo, useRef, useState } from "react";
import { useNavigate } from "react-router";
import type { Theme } from "@/bindings";
import { scrim, useKeyboard } from "@/components/Dialog";
import { Icon, type IconName } from "@/components/Icon";
import { Leaves } from "@/components/Moves";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/errors";
import { search, type Findable } from "@/lib/search";
import { useAllWork, useAppSettings, useChangeAllWork, useProjects, useSetTheme, useWorkspaces } from "@/queries/hooks";
import { useCodeFiles } from "@/queries/code";
import { useLibraryItems } from "@/queries/library";
import { toast } from "sonner";
import { useMyWork, type Work } from "@/screens/work/useMyWork";
import { showShortcuts } from "./shortcuts";
import { own, sections } from "./sections";

interface Entry extends Findable {
  id: string;
  icon: IconName;
  /** Where it belongs. */
  about?: string;
  run: () => void;
}

/** Most entries that are shown at once. More of them help nobody, and typing goes on. */
const MOST = 50;
/** From so many letters on, tasks are looked through. Before that there would be too many. */
const FROM = 2;

/** Every page of a project, by its own name. */
const pages: [name: string, tab: string][] = [["Project", "overview"], ["Code", "code"], ["Branches", "branches"], ["Board", "board"], ["Documents", "docs"], ["Plan", "plan"], ["Order of the tasks", "graph"], ["Roadmap and time", "roadmap"], ["Requests", "requests"], ["Budget", "budget"], ["Library", "library"], ["Reports", "reports"], ["Project settings", "settings"]];
const icons: Record<Work["kind"], IconName> = { Talk: "note", Task: "task", "Several projects": "links", Document: "file", "Not sent": "edit" };

/** Everything that can be opened or done from here. Tasks are read only when somebody looks for one. */
function useEntries(workspaceId: string | null, projectId: string | null, typed: string): { entries: Entry[]; isReading: boolean; isPart: boolean } {
  const navigate = useNavigate();
  const ofProjects = useProjects(workspaceId ?? "");
  const projects = ofProjects.data;
  const workspaces = useWorkspaces().data;
  const library = useLibraryItems(workspaceId ?? "");
  const items = library.data;
  const work = useAllWork().data;
  const change = useChangeAllWork();
  const theme = useAppSettings().data?.theme;
  const setTheme = useSetTheme();
  const wantsTasks = typed.trim().length >= FROM;
  const mine = useMyWork(workspaceId ?? "", wantsTasks);
  const files = useCodeFiles(projectId ?? "", wantsTasks && projectId !== null);

  const go = (label: string, kind: string, icon: IconName, to: string): Entry => ({ id: `${kind} ${to}`, label, kind, icon, run: () => void navigate(to) });
  const act = (label: string, icon: IconName, run: () => void): Entry => ({ id: `action ${label}`, label, kind: "action", icon, run });
  const say = { onError: (e: unknown) => void toast.error(errorMessage(e)) };
  const next: Theme = theme === "light" ? "dark" : "light";
  const open = projects?.find((p) => p.project.id === projectId)?.project;
  const running = work?.running ?? 0;
  const entries = [
    ...(open ? [go(`Plan something in ${open.name}`, "action", "plus", `/p/${open.id}/plan`)] : []),
    ...(workspaceId && (projects?.length ?? 0) > 1 ? [go("New workspace task", "action", "plus", `/w/${workspaceId}/changes/new`)] : []),
    ...(running > 0 ? [act("Pause all", "pause", () => change.mutate("pause", say))] : (work?.paused ?? 0) > 0 ? [act("Resume all", "play", () => change.mutate("resume", say))] : []),
    ...(workspaceId ? [go("Write the library as files into projects", "action", "library", `/w/${workspaceId}/library/apply`)] : []),
    ...(theme ? [act(`Use the ${next} theme`, "sun", () => setTheme.mutate(next, say))] : []),
    ...(workspaceId ? [...own, ...sections].map((s) => go(s.label, "page", s.icon, s.path(workspaceId))) : []),
    ...(open ? pages.map(([name, tab]) => go(`${open.name}: ${name}`, "page", "file", `/p/${open.id}/${tab}`)) : []),
    act("Show the shortcuts", "search", showShortcuts),
    go("Settings", "page", "settings", "/settings"),
    go("Setup", "page", "wrench", "/setup"),
    go("Debug", "page", "wrench", "/debug"),
    ...(projects ?? []).map(({ project: p }) => go(p.name, "project", "folder", `/p/${p.id}`)),
    // What is still to do comes before what is over.
    ...(wantsTasks ? mine.items : []).map((w) => ({ ...go(w.title, w.kind.toLowerCase(), icons[w.kind], w.to), id: w.id, words: `${w.place}\n${w.words}`, about: w.place })),
    ...(workspaces ?? []).filter((w) => w.id !== workspaceId).map((w) => go(w.name, "workspace", "home", `/w/${w.id}`)),
    ...(items ?? []).map((i) => go(i.name, i.body.kind.replaceAll("_", " "), "library", `/w/${workspaceId}/library?item=${i.id}`)),
    ...(open && wantsTasks ? (files.data?.paths ?? []).map((path) => go(path, `file of ${open.name}`, "file", `/p/${open.id}/code?file=${encodeURIComponent(path)}`)) : []),
  ];
  const isPart = [ofProjects, library].some((q) => q.isError && !q.data) || (wantsTasks && Boolean(mine.failed));
  return { entries, isReading: wantsTasks && (mine.isReading || (open !== undefined && files.isPending)), isPart };
}

function Content({ workspaceId, projectId, onClose }: { workspaceId: string | null; projectId: string | null; onClose: () => void }) {
  const [typed, setTyped] = useState("");
  const [picked, setPicked] = useState<string | null>(null);
  const id = useId();
  const list = useRef<HTMLUListElement>(null);
  const wanted = useDeferredValue(typed);
  const { entries, isReading, isPart } = useEntries(workspaceId, projectId, wanted);
  const found = useMemo(() => search(entries, wanted), [entries, wanted]);
  const shown = found.slice(0, MOST);
  // By its id: more can come in above it while tasks are read. The first one when it is gone.
  const at = Math.max(0, shown.findIndex((e) => e.id === picked));
  useEffect(() => {
    list.current?.children[at]?.scrollIntoView?.({ block: "nearest" });
  }, [at]);

  const choose = (entry: Entry | undefined) => {
    if (!entry) return;
    onClose();
    entry.run();
  };
  // Somebody who types quickly presses Enter before the list has followed. Then it waits, and never runs an old entry.
  const isReady = typed === wanted && (!isReading || picked !== null);
  const isPressed = useRef(false);
  useEffect(() => {
    if (!isPressed.current || !isReady) return;
    isPressed.current = false;
    choose(shown[at]);
  });
  // By what it is: a screen reader says it again only when this changes.
  const idOf = (entry: Entry) => `${id}-${entry.id.replace(/\W/g, "_")}`;
  const move = (by: number) => shown.length > 0 && setPicked(shown[(at + by + shown.length) % shown.length]!.id);
  const count = isReading ? "Looking through your work" : found.length > MOST ? `The best ${MOST} of ${found.length}. Type more to find less.` : `${found.length} found`;
  return (
    <>
      <div className="flex h-12 shrink-0 items-center gap-2 border-b border-line2 px-4">
        <Icon name="search" />
        <input
          autoFocus
          role="combobox"
          aria-label="Search or run"
          aria-expanded
          aria-autocomplete="list"
          aria-controls={id}
          aria-activedescendant={shown[at] && idOf(shown[at])}
          className="h-8 min-w-0 flex-1 bg-transparent outline-none placeholder:text-fg3"
          placeholder="Find a talk, task, document, file or page, or run an action"
          spellCheck={false}
          autoComplete="off"
          value={typed}
          onChange={(e) => {
            setTyped(e.target.value);
            setPicked(null);
            isPressed.current = false;
          }}
          onKeyDown={(e) => {
            // Enter also ends a word that is written with an input method. WebKit says so only by this number.
            if (e.nativeEvent.isComposing || e.keyCode === 229) return;
            const by = { ArrowDown: 1, ArrowUp: -1 }[e.key];
            if (by) move(by);
            else if (e.key !== "Enter") return;
            else if (isReady) choose(shown[at]);
            else isPressed.current = true;
            e.preventDefault();
          }}
        />
        <kbd className="kbd">esc</kbd>
      </div>
      <ul ref={list} id={id} role="listbox" aria-label="What was found" className="scroll min-h-0 flex-1 p-2">
        {shown.map((entry, i) => (
          <li
            key={entry.id}
            id={idOf(entry)}
            role="option"
            aria-selected={i === at}
            className={cn("nav cursor-pointer", i === at && "bg-raise text-fg")}
            onPointerMove={() => i !== at && setPicked(entry.id)}
            onClick={() => choose(entry)}
          >
            <Icon name={entry.icon} />
            <span className="min-w-0 flex-1 truncate" title={entry.label}>
              {entry.label}
            </span>
            {entry.about && <span className="max-w-40 truncate text-xs text-fg3">{entry.about}</span>}
            <span className="n">{entry.kind}</span>
          </li>
        ))}
      </ul>
      {isPart && !isReading && (
        <p role="alert" className="px-4 pb-4 text-failed">
          Some of it could not be read, so something can be missing here.
        </p>
      )}
      {shown.length === 0 && !isReading && !isPart && <p className="px-4 pb-4 text-fg2">Nothing matches. Try the key of a task, such as BIL-32.</p>}
      <div className="flex shrink-0 flex-wrap gap-x-4 border-t border-line px-4 py-2 text-xs text-fg2">
        <span>↑ ↓ to move</span>
        <span>Enter to open</span>
        <span>Esc to close</span>
        <span role="status" className="ml-auto">
          {typed.trim() ? count : ""}
        </span>
      </div>
    </>
  );
}

/** Finds and opens everything with the keyboard alone. */
export function Palette({ open, onOpenChange, ...where }: { open: boolean; onOpenChange: (open: boolean) => void; workspaceId: string | null; projectId: string | null }) {
  const keyboard = useKeyboard();
  return (
    <D.Root open={open} onOpenChange={onOpenChange}>
      <D.Portal container={document.querySelector<HTMLElement>(".app")}>
        <D.Overlay className={scrim} />
        <D.Content {...keyboard} className="dlg fixed top-(--top) inset-x-0 z-50 mx-auto flex max-h-[min(484px,calc(100vh-var(--top)-16px))] w-[600px] max-w-[90vw] flex-col [--top:min(96px,12vh)]">
          <Leaves of={keyboard.ref} />
          <D.Title className="sr-only">Search or run</D.Title>
          <D.Description className="sr-only">Type to find a talk, a task, a document, a file, a page or an action.</D.Description>
          <Content {...where} onClose={() => onOpenChange(false)} />
        </D.Content>
      </D.Portal>
    </D.Root>
  );
}
