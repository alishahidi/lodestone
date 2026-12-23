import { useEffect, useRef, useState } from "react";
import type { FoundState, ReviewItem, SourceReview } from "@/bindings";
import { Button } from "@/components/Button";
import { DiffView } from "@/components/DiffView";
import { EmptyState } from "@/components/Feedback";
import { Section } from "@/components/Section";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/errors";
import { plural } from "@/lib/format";
import { changesOf } from "./FileDiff";
import { itemText } from "./itemText";
import { kinds } from "./kinds";

const words: Record<FoundState, string> = {
  new: "new",
  same: "in your library already",
  updated: "newer than yours",
  changed: "different from yours",
  refused: "cannot be taken",
};

const canTake = ({ state }: ReviewItem) => state !== "same" && state !== "refused";

/** Hooks and servers start programs. From another computer they are only taken when the user says so. */
const runsProgram = ({ kind, body }: ReviewItem) =>
  kind === "hook" || (body?.kind === "mcp_server" && body.server.type === "stdio");

/** What is chosen before the user changes it: what is new, but nothing that needs a second look. */
function firstChoice({ kind, items }: SourceReview): number[] {
  const isFine = (item: ReviewItem) =>
    (item.state === "new" || item.state === "updated") && item.kind !== "context" && !(kind === "git" && runsProgram(item));
  return items.flatMap((item, at) => (isFine(item) ? [at] : []));
}

const lines = (item: ReviewItem) =>
  item.body ? changesOf(item.now ? itemText(item.now.body) : null, itemText(item.body)).filter((l) => l !== "@@ new file @@") : [];

function OpenItem({ item }: { item: ReviewItem }) {
  const about = [
    item.why,
    item.state === "changed" && item.now && `Taking it replaces what "${item.now.name}" says now.`,
    runsProgram(item) && "It starts a program on this computer. Read the command before you take it.",
    ...item.notes,
  ].filter((t): t is string => Boolean(t));
  const changes = lines(item);
  return (
    <section className="flex min-w-0 flex-col gap-2" aria-label={item.name}>
      <div className="hd">
        <h2 className="min-w-0 truncate">{item.name}</h2>
        <span className="min-w-0 truncate text-xs text-fg3" title={item.place}>
          {item.place}
        </span>
      </div>
      {about.map((text) => (
        <p key={text} className="wrap-anywhere text-fg2">
          {text}
        </p>
      ))}
      {changes.length > 0 && <DiffView lines={changes} label={item.now ? `Changes in ${item.name}` : `Text of ${item.name}`} />}
      {changes.length === 0 && item.body && <p className="py-3 text-fg2">It says the same as your library.</p>}
    </section>
  );
}

/** What was left out, folded together when it is a lot. */
function Notes({ notes }: { notes: string[] }) {
  if (notes.length === 0) return null;
  return (
    <details open={notes.length <= 3}>
      <summary className="cursor-pointer py-1 text-fg2">{`${plural(notes.length, "note")} about this source`}</summary>
      <ul className="text-fg2">
        {notes.map((note) => (
          <li key={note} className="py-1 wrap-anywhere">
            {note}
          </li>
        ))}
      </ul>
    </details>
  );
}

/** Shows each item of a source beside the library. Nothing is taken before the user has seen it and says so. */
export function Review({ review, busy, error, keepsFocus = false, onTake, onAgain, onBack }: {
  review: SourceReview;
  busy: boolean;
  /** Why taking the items did not work. */
  error: unknown;
  /** Whether the keyboard stays where it is, and does not go to the name of the source. */
  keepsFocus?: boolean;
  onTake: (chosen: number[]) => void;
  /** Reads the source again. */
  onAgain: () => void;
  onBack: () => void;
}) {
  const { items, notes, gone, name } = review;
  const [chosen, setChosen] = useState(() => firstChoice(review));
  const [open, setOpen] = useState<number | null>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  // The form that had the keyboard is gone.
  const [takesFocus] = useState(!keepsFocus);
  useEffect(() => {
    if (takesFocus) heading.current?.focus();
  }, [takesFocus]);

  const flip = (at: number, on: boolean) => setChosen(on ? [...chosen, at] : chosen.filter((c) => c !== at));
  const all = items.flatMap((item, at) => (canTake(item) ? [at] : []));
  const groups = kinds
    .map((k) => ({ ...k, rows: items.flatMap((item, at) => (item.kind === k.kind ? [{ item, at }] : [])) }))
    .filter((k) => k.rows.length > 0);
  const shown = items[open ?? groups[0]?.rows[0]?.at ?? 0];
  const isUpdate = chosen.length > 0 && chosen.every((at) => items[at]?.state !== "new");
  const button = busy ? "Taking" : chosen.length === 0 ? "Nothing chosen" : `${isUpdate ? "Update" : "Add"} ${plural(chosen.length, "item")}`;

  return (
    <div className="flex min-w-0 flex-col gap-4">
      <div className="flex min-w-0 flex-wrap items-center gap-x-4 gap-y-2">
        <div className="min-w-0 flex-1">
          <h2 ref={heading} tabIndex={-1} className="truncate text-base font-bold">
            {name}
          </h2>
          <p className="wrap-anywhere text-fg2">
            {items.length > 0 && all.length === 0
              ? "Your library has everything from here that it can use."
              : "Look at the items before they join your library. Your projects get them when you apply the library."}
          </p>
        </div>
        <Button variant="quiet" disabled={busy} onClick={onBack}>
          Back
        </Button>
        {all.length > 0 && (
          <Button variant="primary" aria-disabled={busy || chosen.length === 0} onClick={() => !busy && chosen.length > 0 && onTake(chosen)}>
            {button}
          </Button>
        )}
      </div>
      {Boolean(error) && (
        <div className="band" role="alert">
          <span className="min-w-0 flex-1">{errorMessage(error)}</span>
          <Button onClick={onAgain}>Look again</Button>
        </div>
      )}
      <Notes notes={notes} />
      {gone.length > 0 && (
        <p className="wrap-anywhere text-fg2">{`Not in this source any more: ${gone.join(", ")}. Your library keeps ${gone.length === 1 ? "it" : "them"}.`}</p>
      )}
      {shown ? (
        <div className="grid grid-cols-[minmax(220px,340px)_minmax(0,1fr)] items-start gap-6 max-[900px]:grid-cols-1">
          <div className="flex min-w-0 flex-col gap-4">
            {all.length > 0 && (
              <div className="flex gap-2">
                <Button variant="quiet" onClick={() => setChosen(all)}>
                  Choose all
                </Button>
                <Button variant="quiet" onClick={() => setChosen([])}>
                  Choose none
                </Button>
              </div>
            )}
            {groups.map(({ kind, title, rows }) => (
              <Section key={kind} title={title}>
                <ul>
                  {rows.map(({ item, at }) => (
                    <li key={at} className={cn("li gap-0! py-0!", item === shown && "picked")}>
                      <label className="ck px-2">
                        <input
                          type="checkbox"
                          aria-label={`Take ${item.name}`}
                          checked={chosen.includes(at)}
                          disabled={busy || !canTake(item)}
                          onChange={(e) => flip(at, e.target.checked)}
                        />
                      </label>
                      <button
                        type="button"
                        className="min-h-10 min-w-0 flex-1 cursor-pointer py-1 pr-2 text-left"
                        aria-current={item === shown || undefined}
                        onClick={() => setOpen(at)}
                      >
                        <span className="block truncate">{item.name}</span>
                        <span className="block truncate text-xs text-fg3">
                          {[words[item.state], ...(runsProgram(item) ? ["runs a program"] : [])].join(", ")}
                        </span>
                      </button>
                    </li>
                  ))}
                </ul>
              </Section>
            ))}
          </div>
          <OpenItem key={shown.place + shown.name} item={shown} />
        </div>
      ) : (
        <EmptyState text="There is nothing here that the library can use. Choose a folder with CLAUDE.md, .claude, skills or a pack." />
      )}
    </div>
  );
}
