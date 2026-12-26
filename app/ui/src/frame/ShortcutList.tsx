import { useEffect } from "react";
import { useLocation, useMatch, useNavigate } from "react-router";
import { Dialog } from "@/components/Dialog";
import { taskPath } from "@/lib/tasks";
import { waitingIn, type Waiting } from "@/lib/waiting";
import { requestPath } from "@/lib/walks";
import { useOpenWalks } from "@/queries/walks";
import { useAllWork, useChangeAllWork, useHealth, useProjects, useWorkNow } from "@/queries/hooks";
import { hasDialog } from "./hasDialog";
import { shortcutOf, shortcuts, useShortcutList } from "./shortcuts";

/** Where something that needs the user is decided. */
function placeOf(w: Waiting): string {
  if (w.kind === "ask") return taskPath({ id: w.ask.task_id, project_id: w.ask.project_id });
  if (w.kind === "walk") return requestPath(w.view);
  return w.kind === "task" ? taskPath(w.item.task) : `/p/${w.projectId}/plan`;
}

/** The next one after where the user is now, and from the last the first again. */
export function nextPlace(waiting: Waiting[], here: string): string | null {
  const places = [...new Set(waiting.map(placeOf))];
  return places[(places.indexOf(here) + 1) % places.length] ?? null;
}

/** Listens for the shortcuts of the window, and shows their list. */
export function Shortcuts({ workspaceId }: { workspaceId: string | null }) {
  const { isOpen, setOpen } = useShortcutList();
  const navigate = useNavigate();
  const { pathname, search } = useLocation();
  const projectId = useMatch("/p/:id/*")?.params.id;
  const projects = useProjects(workspaceId ?? "").data;
  const work = useWorkNow(workspaceId ?? "").data;
  const walks = useOpenWalks(workspaceId ?? "").data;
  const all = useAllWork().data;
  const change = useChangeAllWork();
  const claudeMissing = useHealth().data?.claude.found === false;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const name = shortcutOf(e);
      if (!name || name === "search") return;
      e.preventDefault();
      // The drawer of a task may stay behind the next one; every other dialog wants an answer first.
      if (e.repeat || (hasDialog() && !(name === "next" && search.includes("task=")))) return;
      if (name === "list") setOpen(true);
      if (name === "next") {
        const to = nextPlace(work ? waitingIn(work, walks) : [], pathname + search);
        if (to) void navigate(to);
      }
      if (name === "request") {
        const only = projects?.length === 1 ? projects[0]?.project.id : undefined;
        const id = projectId ?? only;
        if (id) void navigate(`/p/${id}`, { state: { write: true } });
        else if (workspaceId) void (projects?.length ? navigate(`/w/${workspaceId}`, { state: { write: true } }) : navigate(`/w/${workspaceId}/projects`));
      }
      if (name === "pause" && !change.isPending) {
        if ((all?.running ?? 0) > 0) change.mutate("pause");
        else if ((all?.paused ?? 0) > 0 && !claudeMissing) change.mutate("resume");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });
  return (
    <Dialog open={isOpen} onOpenChange={setOpen} title="Shortcuts" description="They work on every screen.">
      <dl className="grid grid-cols-[max-content_minmax(0,1fr)] items-center gap-x-4 gap-y-2">
        {shortcuts.map((s) => (
          <div key={s.name} className="contents">
            <dt>
              <kbd className="kbd">{s.keys}</kbd>
            </dt>
            <dd>{s.what}</dd>
          </div>
        ))}
        <div className="contents">
          <dt>
            <kbd className="kbd">Ctrl+Enter</kbd>
          </dt>
          <dd>Send what you wrote in a box</dd>
        </div>
      </dl>
    </Dialog>
  );
}
