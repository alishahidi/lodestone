import { useEffect, useRef, useState } from "react";
import { Link, useSearchParams } from "react-router";
import type { LibraryItem, ProjectSummary } from "@/bindings";
import { Button } from "@/components/Button";
import { EmptyState, ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { contextMenu } from "@/components/ContextMenu";
import { Icon } from "@/components/Icon";
import type { MenuItem } from "@/components/Menu";
import { Panes } from "@/components/Panes";
import { Select } from "@/components/Select";
import { cn } from "@/lib/cn";
import { markPlace } from "@/lib/markPage";
import { useProjects } from "@/queries/hooks";
import { useLibraryItems, useSwitchItem } from "@/queries/library";
import { draftKey, useLibraryDrafts } from "@/stores/library";
import { DeleteItem, ItemEditor, originOf, type Shelf } from "./ItemEditor";
import { itemsIn, kinds, type Kind } from "./kinds";
import { Wish } from "./Wish";

/** Who uses an item, in a few words. */
function usersOf(item: LibraryItem, projects: ProjectSummary[]): string {
  if (!item.used_by) return "every project";
  const names = projects.filter((p) => item.used_by?.includes(p.project.id)).map((p) => p.project.name);
  // The projects can be loading, or not readable.
  return names.join(", ") || (item.used_by.length > 0 ? "some projects" : "no project");
}

function Row({ item, shelf, projects, open, onOpen, onDelete }: {
  item: LibraryItem;
  shelf: Shelf;
  projects: ProjectSummary[];
  open: boolean;
  /** Opens it, or the version that this project has now. */
  onOpen: (id: string) => void;
  onDelete: () => void;
}) {
  const flip = useSwitchItem(shelf.project?.id ?? null);
  const unsaved = useLibraryDrafts((s) => s.drafts[draftKey(shelf.project?.id ?? shelf.workspaceId, item)] !== undefined);
  const about = [
    shelf.project ? originOf(item) : usersOf(item, projects),
    ...(item.body.kind === "skill" && item.body.tags?.length ? [`for ${item.body.tags.join(" or ")} tasks`] : []),
    ...(item.enabled ? [] : ["off"]),
    ...(unsaved ? ["not saved"] : []),
  ].join(", ");
  // One that only the workspace has cannot be deleted from a project.
  const isOwn = !shelf.project || item.project_id;
  const items = (): MenuItem[] => [
    { label: "Open", icon: "library", onSelect: () => onOpen(item.id) },
    {
      label: item.enabled ? "Switch off" : "Switch on",
      icon: item.enabled ? "pause" : "play",
      why: unsaved ? "It has changes that are not saved" : null,
      onSelect: () => {
        const isStill = markPlace();
        flip.mutate({ item, on: !item.enabled }, { onSuccess: (id) => open && id !== item.id && isStill() && onOpen(id) });
      },
    },
    ...(isOwn ? [{ label: item.overrides_id ? "Delete this version" : "Delete", icon: item.overrides_id ? "undo" as const : "trash" as const, danger: true, onSelect: onDelete }] : []),
  ];
  const row = useRef<HTMLLIElement>(null);
  // A link can open an item far down the list.
  useEffect(() => {
    if (open) row.current?.scrollIntoView?.({ block: "nearest" });
  }, [open]);
  return (
    <li ref={row}>
      <button type="button" className={cn("rowbtn block px-3 py-2", open && "on")} aria-current={open || undefined} onClick={() => onOpen(item.id)} {...contextMenu(item.name, items)}>
        <span className={cn("block truncate", !item.enabled && "text-fg3")} title={item.name}>{item.name}</span>
        <span dir="auto" className="block truncate text-xs text-fg3" title={about}>
          {about}
        </span>
      </button>
    </li>
  );
}

function Content({ all, shelf, projects }: { all: LibraryItem[]; shelf: Shelf; projects: ProjectSummary[] }) {
  const [params, setParams] = useSearchParams();
  const items = itemsIn(all, shelf.project?.id ?? null);
  const asked = params.get("item");
  // A link can name an item that this project has its own version of.
  const named = asked ? items.find((i) => i.id === asked || i.overrides_id === asked) : undefined;
  const kind: Kind = named?.body.kind ?? kinds.find((k) => k.kind === params.get("kind"))?.kind ?? "rule";
  const isNew = !named && params.has("new");
  const own = items.filter((i) => i.body.kind === kind);
  const item = isNew ? null : (named ?? own[0] ?? null);
  const last = useRef(item?.id);
  useEffect(() => {
    // An item that was deleted takes the button with it that opened the dialog.
    if (last.current !== item?.id && document.activeElement === document.body) document.getElementById("main")?.focus();
    last.current = item?.id;
  }, [item?.id]);
  const { title, one } = kinds.find((k) => k.kind === kind) ?? { title: "", one: "" };

  const hasNew = useLibraryDrafts((s) => s.drafts[draftKey(shelf.project?.id ?? shelf.workspaceId, kind)] !== undefined);

  const openKind = (next: Kind) => setParams({ kind: next }, { replace: true });
  const openNew = () => setParams({ kind, new: "1" }, { replace: true });
  const [created, setCreated] = useState<string | null>(null);
  const openItem = (id: string | null, isCreated = false) => {
    setCreated(isCreated ? id : null);
    setParams(id ? { item: id } : { kind }, { replace: true });
  };
  const [deleting, setDeleting] = useState<LibraryItem | null>(null);
  const versions = all.filter((i) => item && !item.project_id && i.overrides_id === item.id).map((i) => i.project_id);

  const left = (
    <>
      <div className="flex shrink-0 items-center gap-2 p-2">
        <Select
          aria-label="Kind"
          className="min-w-0 flex-1"
          value={kind}
          options={kinds.map((k) => ({ value: k.kind, label: k.title, note: String(items.filter((i) => i.body.kind === k.kind).length) }))}
          onChange={openKind}
        />
        <Button aria-label={`New ${one}`} onClick={openNew}><Icon name="plus" />New</Button>
      </div>
      <ul className="scroll flex-1">
        {hasNew && (
          <li>
            <button type="button" className={cn("rowbtn block px-3 py-2", isNew && "on")} aria-current={isNew || undefined} onClick={openNew}>
              <span dir="auto" className="block truncate">{`New ${one}`}</span>
              <span dir="auto" className="block truncate text-xs text-fg3">not saved</span>
            </button>
          </li>
        )}
        {own.map((i) => (
          <Row key={i.id} item={i} shelf={shelf} projects={projects} open={i.id === item?.id} onOpen={openItem} onDelete={() => setDeleting(i)} />
        ))}
        {own.length === 0 && <li className="p-3 text-fg2">Nothing here yet.</li>}
      </ul>
      {kind === "skill" && !shelf.project && (
        <Link className="lk shrink-0 px-3 py-2 text-xs" to={`/w/${shelf.workspaceId}/library/packs`}>
          Get skills from Lodestone, a folder or git
        </Link>
      )}
    </>
  );
  const main = (
    <div className="scroll flex-1 p-4">
      <div className="max-w-[880px] min-w-0">
        {item || isNew ? (
          <ItemEditor
            key={draftKey(shelf.project?.id ?? shelf.workspaceId, item ?? kind)}
            isCreated={item !== null && item.id === created}
            item={item}
            kind={kind}
            shelf={shelf}
            projects={projects}
            ownVersions={projects.filter((p) => versions.includes(p.project.id)).map((p) => p.project.name)}
            onOpen={openItem}
          />
        ) : (
          <EmptyState
            text={`Nothing under ${title} yet.`}
            action={
              <Button variant="primary" onClick={openNew}>
                <Icon name="plus" />
                {`New ${one}`}
              </Button>
            }
          />
        )}
      </div>
    </div>
  );
  return (
    <>
      <Panes name="library" left={left} leftLabel={title} leftWidth={280} main={main} mainLabel="What is open" isMainOpen={named !== undefined || isNew} onBack={() => openKind(kind)} />
      {!shelf.project && <Wish workspaceId={shelf.workspaceId} item={item} />}
      {deleting && (
        <DeleteItem item={deleting} shelf={shelf} onClose={() => setDeleting(null)} onDeleted={() => {
          setDeleting(null);
          if (deleting.id === item?.id) openItem(deleting.overrides_id ?? null);
        }} />
      )}
    </>
  );
}

/** The items by kind, the ones of a kind, and the one that is open. */
export function Items({ shelf }: { shelf: Shelf }) {
  const items = useLibraryItems(shelf.workspaceId);
  const projects = useProjects(shelf.workspaceId);
  if (items.data) {
    return (
      <>
        <OldData title="Could not load the library again" query={items} />
        <Content all={items.data} shelf={shelf} projects={projects.data ?? []} />
      </>
    );
  }
  if (items.isError) {
    return <div className="p-4"><ErrorState title="Could not load the library" error={items.error} onRetry={() => items.refetch()} /></div>;
  }
  return <div className="p-4"><LoadingState as="split" label="Loading the library" rows={8} /></div>;
}
