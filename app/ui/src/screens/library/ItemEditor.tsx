import { useEffect, useRef, useState, type FormEvent } from "react";
import { Link } from "react-router";
import type { LibraryItem, ProjectSummary } from "@/bindings";
import { Button } from "@/components/Button";
import { DiffView } from "@/components/DiffView";
import { DeleteDialog } from "@/components/DeleteDialog";
import { Field, Switch } from "@/components/Field";
import { Select, worded } from "@/components/Select";
import { Icon } from "@/components/Icon";
import { errorMessage } from "@/lib/errors";
import { plural } from "@/lib/format";
import { markPlace } from "@/lib/markPage";
import { MAX_NAME_LENGTH } from "@/lib/names";
import { useDeleteItem, useSaveItem, useSwitchItem } from "@/queries/library";
import { useLibrarySources } from "@/queries/sources";
import { draftKey, useLibraryDrafts, type ItemDraft } from "@/stores/library";
import { BodyFields, Text } from "./BodyFields";
import { changesOf } from "./FileDiff";
import { itemText } from "./itemText";
import { emptyBody, kinds, listPath, type Kind } from "./kinds";

/** Where the items stand that are shown: in a workspace, or in one of its projects. */
export interface Shelf {
  workspaceId: string;
  /** The project whose items these are. `null` for the workspace's own library. */
  project: { id: string; name: string } | null;
}

/** What a project's list says about where an item is from. */
export function originOf(item: LibraryItem): string {
  if (!item.project_id) return "inherited";
  return item.overrides_id ? "overridden here" : "only here";
}

/** Chooses the projects that use an item. */
export function UsedBy({ value, projects, onChange }: {
  value: string[] | null;
  projects: ProjectSummary[];
  onChange: (ids: string[] | null) => void;
}) {
  const flip = (id: string, on: boolean) => onChange(on ? [...(value ?? []), id] : (value ?? []).filter((v) => v !== id));
  return (
    <div className="flex min-w-0 flex-col">
      <Field label="Used by">
        {({ id }) => (
          <Select id={id} value={value ? "some" : "all"} options={worded({ all: "Every project", some: "Only some projects" })} onChange={(used) => onChange(used === "all" ? null : [])} />
        )}
      </Field>
      {value && (
        <fieldset className="flex min-w-0 flex-wrap gap-x-4">
          <legend className="sr-only">Projects that use it</legend>
          {projects.map(({ project: p }) => (
            <label key={p.id} className="ck">
              <input type="checkbox" checked={value.includes(p.id)} onChange={(e) => flip(p.id, e.target.checked)} />
              {p.name}
            </label>
          ))}
          {value.length === 0 && <p className="w-full text-xs text-fg3">Nothing is chosen, so no project uses it.</p>}
        </fieldset>
      )}
    </div>
  );
}

/** Asks before an item goes. */
export function DeleteItem({ item, shelf, onClose, onDeleted }: {
  item: LibraryItem;
  shelf: Shelf;
  onClose: () => void;
  onDeleted: () => void;
}) {
  const del = useDeleteItem();
  const write = useLibraryDrafts((s) => s.write);
  const place = shelf.project?.name ?? "";
  return (
    <DeleteDialog
      name={item.name}
      kind={item.overrides_id ? "this version" : (kinds.find((k) => k.kind === item.body.kind)?.one ?? "item")}
      busy={del.isPending}
      error={del.error ? errorMessage(del.error) : null}
      onClose={onClose}
      onConfirm={() =>
        del.mutate(item.id, {
          onSuccess: () => {
            write(draftKey(shelf.project?.id ?? shelf.workspaceId, item), undefined);
            onDeleted();
          },
        })
      }
    >
      {item.overrides_id
        ? `This removes the version that only ${place} has. It gets the one from the library again. `
        : "This removes it with its older versions from the library. "}
      The next session does not get it any more. Files that you wrote into projects with "Apply" stay until you apply again.
    </DeleteDialog>
  );
}

/** Where an item came from, with the way to look there again. */
function FromSource({ sourceId, workspaceId }: { sourceId: string; workspaceId: string }) {
  const source = useLibrarySources(workspaceId).data?.find((s) => s.id === sourceId);
  if (!source) return null;
  return (
    <p className="wrap-anywhere text-fg2">
      {`Source: ${source.name}. `}
      <Link className="lk" to={`/w/${workspaceId}/library/packs`}>
        Check for updates
      </Link>
    </p>
  );
}

/** Says that the item is not what the draft began with, and shows how the two differ. */
function NewerVersion({ item, draft, onKeep }: { item: LibraryItem; draft: ItemDraft; onKeep: () => void }) {
  const changes = changesOf(itemText(item.body), itemText(draft.body));
  return (
    <div className="flex min-w-0 flex-col gap-2 rounded bg-warnbg p-3" role="alert">
      <p>This was changed in the meantime. Here is the newest version, with what your text changes in it.</p>
      {changes.length > 0 && <DiffView lines={changes} label="Your text beside the newest version" />}
      <div>
        <Button onClick={onKeep}>Keep mine</Button>
      </div>
      <p className="text-fg2">To take the newest version instead, discard yours. Or keep yours, and write what is missing into it.</p>
    </div>
  );
}

/** Reads and changes one item, or writes a new one when `item` is `null`. Mount it anew for another item. */
export function ItemEditor({ item, kind, shelf, projects, ownVersions, isCreated, onOpen }: {
  item: LibraryItem | null;
  kind: Kind;
  shelf: Shelf;
  projects: ProjectSummary[];
  /** The projects that have their own version of this item. */
  ownVersions: string[];
  /** It was new a moment ago, so the form that had the keyboard is gone. */
  isCreated: boolean;
  /** Shows another item, or the first one. `isCreated` says that it is new. */
  onOpen: (id: string | null, isCreated?: boolean) => void;
}) {
  const { workspaceId, project } = shelf;
  const key = draftKey(project?.id ?? workspaceId, item ?? kind);
  const draft = useLibraryDrafts((s) => s.drafts[key]);
  const write = useLibraryDrafts((s) => s.write);
  const save = useSaveItem(workspaceId, project?.id ?? null);
  const flip = useSwitchItem(project?.id ?? null);
  const saveButton = useRef<HTMLButtonElement>(null);
  /** Counts up when a draft is thrown away, so that the fields forget what was typed. */
  const [thrown, setThrown] = useState(0);
  const [deleting, setDeleting] = useState(false);
  useEffect(() => {
    if (isCreated) saveButton.current?.focus();
  }, [isCreated]);

  const saved: ItemDraft = item
    ? { name: item.name, usedBy: item.used_by ?? null, body: item.body, itemId: item.id, version: item.version }
    : { name: "", usedBy: null, body: emptyBody(kind), itemId: null, version: 0 };
  const shown = draft ?? saved;
  const change = (part: Partial<ItemDraft>) => {
    // Not while it is saved: its answer says which item this is now.
    if (save.isError) save.reset();
    write(key, { ...shown, ...part });
  };
  /** Somebody else saved this item since, or the project has its own version now. */
  const isBehind = Boolean(
    draft && item && !save.isPending && !flip.isPending && (draft.itemId !== item.id || draft.version !== item.version),
  );
  const what = kinds.find((k) => k.kind === kind)?.one ?? "item";
  const inherited = Boolean(project && item && !item.project_id);

  /** The first item of a list is open without being named. Its new name can move it, so it is named before that. */
  const stayHere = () => item && onOpen(item.id);

  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (!draft || save.isPending || isBehind) return;
    stayHere();
    const isStill = markPlace();
    save.mutate(
      { item, draft, key },
      // An item that is open already is not opened again: the user can be on the way to another one.
      { onSuccess: (now) => now.id !== item?.id && isStill() && onOpen(now.id, !item) },
    );
  };

  const switchTo = (on: boolean) => {
    if (!item || flip.isPending) return;
    stayHere();
    const isStill = markPlace();
    flip.mutate(
      { item, on },
      {
        onSuccess: (id) => {
          // The project has its own version now. What is typed goes on from there.
          const latest = useLibraryDrafts.getState().drafts[key];
          if (id === item.id) return;
          if (latest) write(key, { ...latest, itemId: id, version: 1 });
          if (isStill()) onOpen(id);
        },
      },
    );
  };

  return (
    <form className="flex min-w-0 flex-col gap-4" aria-label={item ? item.name : `New ${what}`} onSubmit={submit}>
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        <h2 dir="auto" className="min-w-0 truncate text-base font-bold" title={item?.name}>{item ? item.name : `New ${what}`}</h2>
        {project && item && <span className={item.overrides_id ? "text-accent" : "text-fg3"}>{originOf(item)}</span>}
        <span className="ml-auto flex items-center gap-2">
          {item && <Switch checked={item.enabled} onChange={switchTo} label={`Use ${item.name}`} />}
          {item && !inherited && (
            <Button
              variant="quiet"
              iconOnly
              aria-label={item.overrides_id ? "Delete this version" : `Delete ${what}`}
              title={item.overrides_id ? "Delete this version, and use the library's" : `Delete ${what}`}
              onClick={() => setDeleting(true)}
            >
              <Icon name={item.overrides_id ? "undo" : "trash"} />
            </Button>
          )}
          {draft && (
            <Button
              variant="quiet"
              onClick={() => {
                write(key, undefined);
                save.reset();
                setThrown(thrown + 1);
                saveButton.current?.focus();
              }}
            >
              Discard
            </Button>
          )}
          <Button
            ref={saveButton}
            variant="primary"
            type="submit"
            // Not `disabled`: that would lose the focus.
            busy={save.isPending}
            aria-disabled={!draft || isBehind}
            title={draft ? undefined : "Nothing is changed"}
          >
            Save
          </Button>
        </span>
      </div>
      {draft && item && isBehind && (
        <NewerVersion item={item} draft={draft} onKeep={() => {
          save.reset();
          write(key, { ...draft, itemId: item.id, version: item.version });
          saveButton.current?.focus();
        }} />
      )}
      {save.error && !isBehind && (
        <p role="alert" className="text-failed">
          {errorMessage(save.error)}
        </p>
      )}
      {inherited && <p className="text-fg2">{`Saving makes a version for ${project?.name} only.`}</p>}
      {item?.source_id && <FromSource sourceId={item.source_id} workspaceId={workspaceId} />}
      {ownVersions.length > 0 && (
        <p className="text-fg2">{`${plural(ownVersions.length, "project")} with an own version: ${ownVersions.join(", ")}. A change here does not reach ${ownVersions.length === 1 ? "it" : "them"}.`}</p>
      )}
      <div key={thrown} className="flex min-w-0 flex-col gap-4">
        {/* A project's version keeps the name of what it replaces. */}
        {!inherited && !item?.overrides_id && (
          <div className={project ? undefined : "cols grid-cols-2 gap-4! max-[1000px]:grid-cols-1"}>
            <Text label="Name" value={shown.name} maxLength={MAX_NAME_LENGTH} onChange={(name) => change({ name })} />
            {!project && <UsedBy value={shown.usedBy} projects={projects} onChange={(usedBy) => change({ usedBy })} />}
          </div>
        )}
        <BodyFields body={shown.body} listPath={listPath(shown.name)} onChange={(body) => change({ body })} />
      </div>
      {deleting && item && (
        <DeleteItem item={item} shelf={shelf} onClose={() => setDeleting(false)} onDeleted={() => {
          setDeleting(false);
          onOpen(item.overrides_id ?? null);
        }} />
      )}
    </form>
  );
}
