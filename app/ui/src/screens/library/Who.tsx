import { Link } from "react-router";
import type { LibraryItem, ProjectSummary } from "@/bindings";
import { DataTable, type Column } from "@/components/DataTable";
import { EmptyState } from "@/components/Feedback";
import { useUseItem } from "@/queries/library";
import { filePath, itemsIn, kinds } from "./kinds";

/** Which project gets which item, with a tick for each. A tick counts from the next session on. */
export function Who({ workspaceId, items, projects }: { workspaceId: string; items: LibraryItem[]; projects: ProjectSummary[] }) {
  const use = useUseItem(workspaceId);
  const rank = (i: LibraryItem) => kinds.findIndex((k) => k.kind === i.body.kind);
  const shared = itemsIn(items, null).sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name));
  if (shared.length === 0) return <EmptyState text="The library is empty. Write a rule under Items, or get some under Packs." />;
  if (projects.length === 0) return <EmptyState text="This workspace has no projects yet." />;

  const columns: Column<LibraryItem>[] = [
    {
      key: "item",
      header: "Item",
      width: "280px",
      cell: (i) => (
        <span className="block min-w-0">
          <Link className="lk flex min-h-6 items-center" title={i.name} to={`/w/${workspaceId}/library?item=${i.id}`}>
            <span className="truncate">{i.name}</span>
          </Link>
          <span dir="auto" className="block truncate text-xs font-normal text-fg3" title={filePath(i.name, i.body)}>
            {[kinds.find((k) => k.kind === i.body.kind)?.one, ...(i.body.kind === "rule" ? [i.body.paths.join(", ") || "every file"] : []), ...(i.enabled ? [] : ["off"])].join(" · ")}
          </span>
        </span>
      ),
    },
    ...projects.map(({ project: p }): Column<LibraryItem> => ({
      key: p.id,
      header: p.name,
      cell: (i) => {
        const own = items.find((o) => o.project_id === p.id && o.overrides_id === i.id);
        const has = own ? own.enabled : i.enabled && (!i.used_by || i.used_by.includes(p.id));
        return (
          <label className="ck">
            <input
              type="checkbox"
              aria-label={`${p.name} gets ${i.name}`}
              checked={has}
              disabled={!own && !i.enabled}
              onChange={(e) => use({ itemId: i.id, projectId: p.id, on: e.target.checked, all: projects.map((x) => x.project.id) })}
            />
            {own && <span className="text-xs text-fg3">own version</span>}
          </label>
        );
      },
    })),
  ];
  return (
    <div className="flex min-w-0 flex-col gap-4">
      <p className="text-fg2">
        Choose what each project gets. Lodestone tells it to Claude Code at the next session, and writes nothing into your projects. An item that every
        project has also goes to projects that you add later.
      </p>
      <DataTable label="What each project gets" columns={columns} rows={shared} rowKey={(i) => i.id} />
    </div>
  );
}
