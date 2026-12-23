import { open as openFolder } from "@tauri-apps/plugin-dialog";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { tauriEvents, type SourceReview, type Workspace } from "@/bindings";
import { Button } from "@/components/Button";
import { Field, Input, Select } from "@/components/Field";
import { Icon } from "@/components/Icon";
import { errorMessage } from "@/lib/errors";
import { readLastWorkspace } from "@/lib/lastWorkspace";
import { MAX_NAME_LENGTH } from "@/lib/names";
import { useLookAt, useTakeIntoNew, useTakeItems } from "@/queries/sources";
import { Review } from "@/screens/library/Review";

/** The choice for a workspace that is not there yet. */
const NEW = "";

/** Says which library gets the items. */
function Where({ workspaces, into, name, error, busy, onInto, onName }: {
  workspaces: Workspace[];
  into: string;
  name: string;
  error: string | null;
  /** The items are on their way into the library that is chosen. */
  busy: boolean;
  onInto: (id: string) => void;
  onName: (name: string) => void;
}) {
  return (
    <div className="flex min-w-0 flex-wrap gap-4 [&>*]:min-w-52">
      {workspaces.length > 0 && (
        <Field label="Into the library of">
          {({ id }) => (
            <Select id={id} value={into} disabled={busy} onChange={(e) => onInto(e.target.value)}>
              {workspaces.map((w) => (
                <option key={w.id} value={w.id}>
                  {w.name}
                </option>
              ))}
              <option value={NEW}>A new workspace</option>
            </Select>
          )}
        </Field>
      )}
      {into === NEW && (
        <Field label="Name of the new workspace" error={error}>
          {({ id, describedBy, invalid }) => (
            <Input
              id={id}
              aria-describedby={describedBy}
              aria-invalid={invalid}
              value={name}
              disabled={busy}
              maxLength={MAX_NAME_LENGTH}
              onChange={(e) => onName(e.target.value)}
              placeholder="Acme Platform"
            />
          )}
        </Field>
      )}
    </div>
  );
}

/** The folder that is dropped on the window, while this is on the screen. */
function useDroppedFolder(onDrop: (path: string) => void) {
  const latest = useRef(onDrop);
  useEffect(() => {
    latest.current = onDrop;
  });
  useEffect(() => {
    const listening = tauriEvents.dragDrop.listen(({ payload }) => {
      const [path] = payload.paths;
      if (path) latest.current(path);
    });
    return () => void listening.then((stop) => stop());
  }, []);
}

/** Takes the setup that somebody already has into a library: the second step of the first start. */
export function ImportSetup({ workspaces, onBack, onDone }: {
  workspaces: Workspace[];
  onBack: () => void;
  /** Goes on, with the workspace that got something, or without one. */
  onDone: (workspaceId: string | null) => void;
}) {
  const last = readLastWorkspace();
  const [into, setInto] = useState(() => (workspaces.find((w) => w.id === last) ?? workspaces[0])?.id ?? NEW);
  const [name, setName] = useState("");
  const [asked, setAsked] = useState(false);
  /** The same folder beside another library. The keyboard stays where that was chosen. */
  const [isAgain, setIsAgain] = useState(false);
  /** What the user did not want, also beside another library. */
  const [left, setLeft] = useState<string[]>([]);
  const [review, setReview] = useState<SourceReview | null>(null);
  const look = useLookAt();
  const take = useTakeItems();
  const takeIntoNew = useTakeIntoNew();
  const heading = useRef<HTMLHeadingElement>(null);
  const isTaking = take.isPending || takeIntoNew.isPending;
  // The button that had the keyboard is gone.
  const isReading = review === null;
  useEffect(() => {
    if (isReading) heading.current?.focus();
  }, [isReading]);

  const read = (address: string, workspaceId: string) => {
    take.reset();
    takeIntoNew.reset();
    look.mutate({ workspaceId: workspaceId || null, kind: null, address }, { onSuccess: setReview });
  };
  const choose = async () => {
    try {
      const picked = await openFolder({ directory: true, multiple: false, title: "Choose a folder with your setup" });
      if (typeof picked === "string") read(picked, into);
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };
  useDroppedFolder((path) => !look.isPending && isReading && read(path, into));

  const run = (chosen: number[]) => {
    if (!review) return;
    if (into !== NEW) {
      take.mutate({ workspaceId: into, review, chosen }, { onSuccess: () => onDone(into) });
      return;
    }
    setAsked(true);
    if (name.trim()) takeIntoNew.mutate({ name, review, chosen }, { onSuccess: (made) => onDone(made.id) });
  };

  if (review) {
    return (
      <div data-wide className="flex min-w-0 flex-col gap-6">
        <Where
          workspaces={workspaces}
          into={into}
          name={name}
          busy={isTaking}
          error={asked && !name.trim() ? "Give the new workspace a name." : null}
          onInto={(id) => {
            setInto(id);
            setIsAgain(true);
            read(review.address, id);
          }}
          onName={setName}
        />
        <Review
          key={review.id}
          review={review}
          busy={isTaking ? "Taking" : look.isPending ? "Reading" : null}
          isOld={look.isError}
          left={left}
          onLeave={setLeft}
          error={look.error ?? take.error ?? takeIntoNew.error}
          keepsFocus={isAgain}
          onAgain={() => read(review.address, into)}
          onBack={() => {
            look.reset();
            setLeft([]);
            setReview(null);
            setIsAgain(false);
          }}
          onTake={run}
        />
      </div>
    );
  }
  return (
    <div className="flex min-w-0 flex-col gap-6">
      <div className="flex min-w-0 flex-col gap-2">
        <h1 ref={heading} tabIndex={-1} className="text-2xl font-bold">
          Bring an existing setup?
        </h1>
        <p className="text-fg2">
          Point at a folder that already holds instruction files, .claude rules, skills, hooks, settings, MCP configs or docs. You
          review every item before it lands in your library.
        </p>
      </div>
      <div className="flex min-w-0 flex-col items-start gap-3 rounded border border-dashed border-line2 bg-sunk p-8">
        <Icon name="folder" />
        <p>Drop a folder here, or choose one.</p>
        <div className="flex flex-wrap gap-2">
          <Button aria-disabled={look.isPending} onClick={() => !look.isPending && void choose()}>
            {look.isPending ? "Reading" : "Choose folder"}
          </Button>
          {look.isPending && (
            <Button variant="quiet" onClick={() => look.reset()}>
              Cancel
            </Button>
          )}
        </div>
        {look.error && (
          <p role="alert" className="wrap-anywhere text-failed">
            {errorMessage(look.error)}
          </p>
        )}
      </div>
      <div className="flex flex-wrap gap-2">
        <Button variant="quiet" onClick={onBack}>
          Back
        </Button>
        <Button variant="primary" onClick={() => onDone(null)}>
          Continue without importing
        </Button>
      </div>
    </div>
  );
}
