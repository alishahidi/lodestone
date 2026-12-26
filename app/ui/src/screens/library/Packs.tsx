import { open as openFolder } from "@tauri-apps/plugin-dialog";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { useLocation, useNavigate } from "react-router";
import { toast } from "sonner";
import type { LibraryItem, LibrarySource, SourceKind } from "@/bindings";
import { Button } from "@/components/Button";
import { DeleteDialog } from "@/components/DeleteDialog";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Field, Input } from "@/components/Field";
import { Icon } from "@/components/Icon";
import { Section } from "@/components/Section";
import { errorMessage } from "@/lib/errors";
import { useLibraryItems } from "@/queries/library";
import { useLibrarySources, useLookAt, useRemoveSource, useTakeItems, type Place } from "@/queries/sources";
import { Export } from "./Export";
import { countsOf } from "./kinds";
import { Review } from "./Review";
import { FoldersAbove } from "./RulesAbove";

const from: Record<SourceKind, string> = {
  built_in: "comes with Lodestone",
  folder: "from a local folder",
  git: "from git",
};

/** Reads a folder that the user points at, or a git address. */
function Import({ typed, onType, busy, error, onLook }: {
  typed: string;
  onType: (typed: string) => void;
  busy: boolean;
  error: unknown;
  onLook: () => void;
}) {
  const choose = async () => {
    try {
      const picked = await openFolder({ directory: true, multiple: false, title: "Choose a pack or a setup" });
      if (typeof picked === "string") onType(picked);
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (!busy && typed.trim()) onLook();
  };
  return (
    <Section title="Import a pack">
      <form className="flex min-w-0 flex-col gap-4 pt-3" onSubmit={submit}>
        <Field label="Folder or git URL" error={error ? errorMessage(error) : null}>
          {({ id, describedBy, invalid }) => (
            <Input
              id={id}
              aria-describedby={describedBy}
              aria-invalid={invalid}
              value={typed}
              onChange={(e) => onType(e.target.value)}
              placeholder="https://git.example.com/team/pack.git"
              spellCheck={false}
            />
          )}
        </Field>
        <div className="flex flex-wrap gap-2">
          <Button onClick={() => void choose()}>
            <Icon name="folder" />
            Choose folder
          </Button>
          <Button variant="primary" type="submit" busy={busy} aria-disabled={!typed.trim()}>
            Preview pack
          </Button>
        </div>
        <p className="text-fg2">
          A pack, or any folder with CLAUDE.md, .claude, skills or .mcp.json. You review it item by item before anything joins
          your library.
        </p>
      </form>
    </Section>
  );
}

function RemoveSource({ source, onClose }: { source: LibrarySource; onClose: () => void }) {
  const remove = useRemoveSource();
  return (
    <DeleteDialog
      name={source.name}
      kind="its items"
      busy={remove.isPending}
      error={remove.error ? errorMessage(remove.error) : null}
      onClose={onClose}
      onConfirm={() =>
        remove.mutate(source.id, {
          onSuccess: (left) => {
            toast.success(left.length > 0 ? `${source.name} removed. What is yours stays: ${left.join(", ")}.` : `${source.name} removed.`);
            onClose();
          },
        })
      }
    >
      This removes the items that came from it. What you changed since stays in your library, and what you had before it comes back. The next
      session does not get them any more. Files that you wrote into projects with &quot;Apply&quot; stay until you apply again.
    </DeleteDialog>
  );
}

function Installed({ sources, items, busy, onLook }: {
  sources: LibrarySource[];
  items: LibraryItem[];
  busy: boolean;
  onLook: (place: Pick<Place, "kind" | "address">) => void;
}) {
  const [removing, setRemoving] = useState<LibrarySource | null>(null);
  const own = sources.find((s) => s.kind === "built_in");
  return (
    <Section title="Installed packs">
      <ul>
        {sources.map((source) => (
          <li key={source.id} className="li flex-wrap">
            <div className="min-w-0 flex-1 basis-40">
              <p dir="auto" className="truncate">{source.name}</p>
              <p dir="auto" className="truncate text-xs text-fg3" title={source.address || undefined}>
                {[countsOf(items.filter((i) => i.source_id === source.id).map((i) => i.body.kind)) || "no items any more", from[source.kind]].join(", ")}
              </p>
            </div>
            <Button variant="quiet" aria-label={`Remove ${source.name}`} onClick={() => setRemoving(source)}>
              Remove
            </Button>
            <Button aria-label={`Update ${source.name}`} busy={busy} onClick={() => onLook(source)}>
              Update
            </Button>
          </li>
        ))}
        {!own && (
          <li className="li flex-wrap">
            <div className="min-w-0 flex-1 basis-40">
              <p dir="auto" className="truncate">Skills of Lodestone</p>
              <p className="text-xs text-fg3">For APIs, screens, databases, errors and releases. Not in your library yet.</p>
            </div>
            <Button aria-label="Look at the skills of Lodestone" busy={busy} onClick={() => onLook({ kind: "built_in", address: "" })}>
              Look at them
            </Button>
          </li>
        )}
      </ul>
      {removing && <RemoveSource source={removing} onClose={() => setRemoving(null)} />}
    </Section>
  );
}

/** While a source is read. Reading from git can take minutes, so it can be left. */
export function Reading({ onCancel }: { onCancel: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  // Not the button: a held Enter would press it.
  useEffect(() => box.current?.focus(), []);
  return (
    <div ref={box} tabIndex={-1} className="flex min-w-0 flex-col items-start gap-4 [&>[role=status]]:w-full">
      <LoadingState as="split" label="Reading the source" rows={8} />
      <Button onClick={onCancel}>Cancel</Button>
    </div>
  );
}

/** Where items come from, and the library as a folder for other people. `name` is the workspace's. */
export function Packs({ workspaceId, name }: { workspaceId: string; name: string }) {
  const sources = useLibrarySources(workspaceId);
  const items = useLibraryItems(workspaceId);
  const look = useLookAt();
  const take = useTakeItems();
  const navigate = useNavigate();
  /** A folder that somebody dropped into the Inbox. */
  const [asked] = useState((useLocation().state as { address?: string } | null)?.address ?? null);
  const [typed, setTyped] = useState(asked ?? "");
  const review = look.data;
  const isAway = look.isPending || Boolean(review);
  const wasAway = useRef(false);
  const box = useRef<HTMLDivElement>(null);
  const typedFailed = look.isError && !look.variables.kind;
  // The form or the button that had the keyboard was hidden.
  useEffect(() => {
    if (wasAway.current && !isAway) {
      const field = typedFailed ? box.current?.querySelector<HTMLElement>("[aria-invalid=true]") : null;
      (field ?? document.getElementById("main"))?.focus();
    }
    wasAway.current = isAway;
  }, [isAway, typedFailed]);
  const read = (place: Pick<Place, "kind" | "address">) => {
    take.reset();
    look.mutate({ workspaceId, kind: place.kind, address: place.address }, {
      // What was typed has its error below the field. A button in a list has no place for one.
      onError: (e) => place.kind && toast.error(errorMessage(e)),
    });
  };

  const latest = useRef(read);
  useEffect(() => {
    latest.current = read;
  });
  useEffect(() => {
    if (!asked) return;
    // Once: going back to this screen must not read it again.
    navigate(".", { replace: true, state: null });
    latest.current({ kind: null, address: asked });
  }, [asked, navigate]);

  const away = () => {
    if (look.isPending) return <Reading onCancel={() => look.reset()} />;
    if (!review) return null;
    return (
      <Review
        key={review.id}
        review={review}
        busy={take.isPending ? "taking" : null}
        error={take.error}
        onAgain={() => read({ kind: review.kind, address: review.address })}
        onBack={() => look.reset()}
        onTake={(chosen) =>
          take.mutate(
            { workspaceId, review, chosen },
            {
              onSuccess: () => {
                toast.success(`${countsOf(chosen.flatMap((at) => review.items[at]?.kind ?? []))} from ${review.name}. The next session of each project gets them.`);
                look.reset();
                setTyped("");
              },
            },
          )
        }
      />
    );
  };
  const failed = [sources, items].find((q) => q.isError);
  if (failed) return <ErrorState title="Could not load the packs" error={failed.error} onRetry={() => void failed.refetch()} />;
  if (!sources.data || !items.data) return <LoadingState as="split" label="Loading the packs" rows={8} />;
  return (
    <>
      {away()}
      {/* Hidden and not gone: what was typed for a pack stays. */}
      <div ref={box} hidden={isAway}>
        <div className="cols grid-cols-2 max-[1000px]:grid-cols-1">
          <Export workspaceId={workspaceId} name={name} items={items.data} />
          <div className="flex min-w-0 flex-col gap-6">
            <Import
              typed={typed}
              onType={setTyped}
              busy={look.isPending}
              error={look.variables?.kind ? null : look.error}
              onLook={() => read({ kind: null, address: typed })}
            />
            <FoldersAbove workspaceId={workspaceId} busy={look.isPending} onLook={read} />
            <Installed sources={sources.data} items={items.data} busy={look.isPending} onLook={read} />
          </div>
        </div>
      </div>
    </>
  );
}
