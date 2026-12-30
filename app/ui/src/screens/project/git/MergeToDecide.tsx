import { useId, useState } from "react";
import type { Conflict, ConflictPlace, Decision, Explained, MergeDraft, Pick, Project } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { Field, Textarea } from "@/components/Field";
import { Working } from "@/components/Working";
import { Section } from "@/components/Section";
import { StatusLabel } from "@/components/Status";
import { SureButton } from "@/components/SureButton";
import { requestPath } from "@/lib/walks";
import { useWalks } from "@/queries/walks";
import { errorMessage } from "@/lib/errors";
import { plural } from "@/lib/format";
import { useDecide, useDropMerge, useExplainMerge, useFinishMerge, useTryMerge } from "@/queries/git";
import { usePlanning } from "@/stores/planning";
import { useTrustFirst } from "../plan/useTrustFirst";
import { CheckRow } from "../task/Verifier";

/** So many lines around a place are shown, to see where it is. */
const AROUND = 3;

/** By this the line with the branch finds the merge that waits. */
export const MERGE_ID = "merge-to-decide";

interface OpenPlace {
  file: Conflict;
  /** Which place of its file it is. */
  number: number;
  /** Which place of the whole merge it is. */
  index: number;
  place: ConflictPlace;
  before: string;
  after: string;
}

/** The places of all files, in order. */
function placesOf(files: Conflict[]): OpenPlace[] {
  const same = (file: Conflict, at: number) => (file.parts[at]?.same ?? "").replace(/\n$/, "").split("\n").filter((l, i, all) => l || all.length > 1 || i > 0);
  const all = files.flatMap((file) =>
    file.parts.flatMap((part, at) => (part.place ? [{ file, place: part.place, before: same(file, at - 1).slice(-AROUND).join("\n"), after: same(file, at + 1).slice(0, AROUND).join("\n") }] : [])),
  );
  return all.map((one, index) => ({ ...one, index, number: all.slice(0, index).filter((o) => o.file === one.file).length }));
}

const isSame = (a: Pick | undefined, b: Pick) => (typeof a === "object" && typeof b === "object" ? a.own === b.own : a === b);

/** What one side has in a place. */
function Side({ name, text, isThere, wanted, open }: { name: string; text: string; isThere: boolean; wanted?: string; open: OpenPlace }) {
  return (
    <div className="min-w-0">
      <h4 className="text-xs text-fg2 wrap-anywhere">On {name}</h4>
      {wanted && <p dir="auto" className="wrap-anywhere">{wanted}</p>}
      {isThere ? (
        <pre dir="ltr" className="code" tabIndex={0} role="region" aria-label={`${open.file.path} on ${name}, place ${open.index + 1}`}>
          {open.before && <span className="text-fg3">{`${open.before}\n`}</span>}
          <b>{text || "(nothing)\n"}</b>
          {open.after && <span className="text-fg3">{open.after}</span>}
        </pre>
      ) : (
        <p>The file is deleted there.</p>
      )}
    </div>
  );
}

/** One place that two branches changed in different ways, and what the user takes for it. */
function Place({ open, count, draft, said, decided, onDecide }: {
  open: OpenPlace;
  count: number;
  draft: MergeDraft;
  said: Explained | undefined;
  decided: Pick | undefined;
  onDecide: (pick: Pick) => void;
}) {
  const { file, place, index } = open;
  const id = useId();
  const own = typeof decided === "object" && !isSame(decided, { own: said?.text ?? "" }) ? decided.own : undefined;
  const [isWriting, setWriting] = useState(own !== undefined);
  const [text, setText] = useState(own ?? "");
  // What stands in the box is what is merged, also while it is typed.
  const writeOwn = (lines: string) => {
    setText(lines);
    onDecide({ own: lines });
  };
  const bothThere = place.ours_is_there && place.theirs_is_there;
  const from = draft.remote ? `${draft.remote}/${draft.from}` : draft.from;
  const isPlain = !file.is_whole;
  const choice = (label: string, pick: Pick) => (
    <label className="ck">
      <input type="radio" name={id} checked={!isWriting && isSame(decided, pick)} onChange={() => (setWriting(false), onDecide(pick))} />
      <span className="min-w-0 wrap-anywhere">{label}</span>
    </label>
  );
  const take = (name: string, isThere: boolean) => (isThere ? `Take what ${name} has` : `Delete the file, as ${name} did`);
  return (
    <section className="flex min-w-0 flex-col gap-3 border-t border-line py-4" aria-label={`Place ${index + 1} of ${count}, in ${file.path}`}>
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        <StatusLabel status={decided === undefined ? "needs_human" : "done"}>{decided === undefined ? "Not decided" : "Decided"}</StatusLabel>
        <h3 className="min-w-0 wrap-anywhere">
          {`Place ${index + 1} of ${count}, in `}
          <span dir="ltr">{file.path}</span>
        </h3>
      </div>
      {file.is_whole && bothThere ? (
        <p className="text-fg2">Both branches changed this file, and it cannot be joined line by line. Take one of the two.</p>
      ) : (
        <div className="grid min-w-0 gap-4 min-[900px]:grid-cols-2">
          <Side name={draft.into} text={place.ours} isThere={place.ours_is_there} wanted={said?.ours_wanted} open={open} />
          <Side name={from} text={place.theirs} isThere={place.theirs_is_there} wanted={said?.theirs_wanted} open={open} />
        </div>
      )}
      {said && isPlain && (
        <div className="min-w-0">
          <h4 className="text-xs text-fg2">Claude Code would take</h4>
          <pre dir="ltr" className="code" tabIndex={0} role="region" aria-label={`The suggestion for place ${index + 1}`}>{said.text || "(nothing)"}</pre>
          <p dir="auto" className="wrap-anywhere">{said.why}</p>
          {!said.is_sure && <StatusLabel status="needs_human">It is not sure. Look closely.</StatusLabel>}
        </div>
      )}
      <fieldset className="flex min-w-0 flex-col items-start gap-1">
        <legend className="sr-only">{`What to take for place ${index + 1}`}</legend>
        {choice(take(draft.into, place.ours_is_there), "ours")}
        {choice(take(from, place.theirs_is_there), "theirs")}
        {isPlain && choice(`Take both, first ${draft.into}`, "both")}
        {isPlain && said && choice("Take what Claude Code suggests", { own: said.text })}
        {isPlain && (
          <label className="ck">
            <input type="radio" name={id} checked={isWriting} onChange={() => (setWriting(true), writeOwn(text || (said?.text ?? place.ours)))} />
            <span>Write it myself</span>
          </label>
        )}
      </fieldset>
      {isWriting && (
        <Field label="These lines will stand there">
          {({ id: box }) => <Textarea id={box} dir="ltr" spellCheck={false} rows={Math.min(12, text.split("\n").length + 1)} value={text} onChange={(e) => writeOwn(e.target.value)} />}
        </Field>
      )}
    </section>
  );
}

/** A merge in which both branches changed the same lines: the user decides each place, then it is merged. */
export function MergeToDecide({ project, draft, onDecided, isGoing = false }: {
  project: Project;
  draft: MergeDraft;
  /** The merge belongs to a request, which looks at it and tests it before the branch gets it. So nothing is merged here. */
  onDecided?: () => void;
  isGoing?: boolean;
}) {
  const decide = useDecide(project.id);
  const explain = useExplainMerge(project.id);
  const attempt = useTryMerge(project.id);
  const finish = useFinishMerge(project.id);
  const drop = useDropMerge(project.id);
  const { withTrust, dialog } = useTrustFirst(project);
  const hasDraft = usePlanning((s) => Boolean(s.settingDrafts[`${project.id}/checks`]));
  const places = placesOf(draft.files);
  const pickOf = (p: OpenPlace) => draft.decisions.find((d) => d.path === p.file.path && d.number === p.number)?.pick;
  const left = places.filter((p) => pickOf(p) === undefined).length;
  // What could not be kept is not what would be merged.
  const isUnsaved = decide.isPending || decide.isError;
  const isBusy = finish.isPending || drop.isPending;
  const cannot = left > 0 || isUnsaved;
  const why = left > 0 ? "First decide each place" : undefined;
  const error = decide.error ?? explain.error ?? attempt.error ?? finish.error ?? drop.error;
  const onDecide = (p: OpenPlace, pick: Pick) => {
    // What was tried was another merge.
    attempt.reset();
    decide.mutate({ path: p.file.path, number: p.number, pick } satisfies Decision);
  };
  // A request that waits for these lines looks at the merge and tests it. Ending it here would go around that.
  const waits = useWalks(project.id).data?.find(({ walk }) => walk.merge?.from === draft.from && walk.merge.into === draft.into && walk.steps.find((s) => s.state !== "done" && s.state !== "skipped")?.kind === "prepare");
  const from = draft.remote ? `${draft.remote}/${draft.from}` : draft.from;
  return (
    <div id={MERGE_ID} tabIndex={-1}>
    <Section title="A merge waits for you" note={left > 0 ? `${left} of ${places.length} to decide` : "all decided"}>
      <div className="flex min-w-0 flex-col gap-3 py-3">
        <p className="wrap-anywhere">
          <b dir="ltr">{from}</b> goes into <b dir="ltr">{draft.into}</b>. Both changed the same lines in {plural(draft.files.length, "file")}. Say for each place what should stand there. Nothing is merged yet, and your files are as they were.
        </p>
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          <Button busy={explain.isPending} title="It reads only these places, and uses a few tokens." onClick={() => explain.mutate()}>
            {draft.explained.length > 0 ? "Explain it again" : "Let Claude Code explain it"}
          </Button>
          <Working of={explain}>reads these places</Working>
        </div>
      </div>
      {places.map((p) => (
        <Place key={p.index} open={p} count={places.length} draft={draft} said={draft.explained.find((e) => e.place === p.index)} decided={pickOf(p)} onDecide={(pick) => onDecide(p, pick)} />
      ))}
      <div className="flex min-w-0 flex-col gap-3 border-t border-line py-4">
        {attempt.data &&
          (attempt.data.length === 0 ? (
            <p className="flex min-w-0 flex-wrap items-center gap-2">
              {hasDraft ? <span className="text-human">The commands you typed in Settings are not saved yet.</span> : <span className="text-fg2">This project has no commands to try it with.</span>}
              <LinkButton to={`/p/${project.id}/settings`}>{hasDraft ? "Save them in Settings" : "Add them in Settings"}</LinkButton>
            </p>
          ) : (
            <ul aria-label="How the merge does with your checks">
              {attempt.data.map((check) => (
                <CheckRow key={check.kind} check={check} criteria={[]} />
              ))}
            </ul>
          ))}
        {error && <p role="alert" className="text-failed wrap-anywhere">{errorMessage(error)}</p>}
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          {onDecided && <Button variant="primary" busy={isGoing} disabled={cannot} title={why} onClick={onDecided}>Go on with these lines</Button>}
          {!onDecided && waits && <LinkButton variant="primary" to={requestPath(waits)}>Go back to the request</LinkButton>}
          {!onDecided && !waits && <SureButton variant="primary" sure="Merge it now" busy={isBusy} off={cannot} title={why} onConfirm={() => finish.mutate(undefined)}>
            Finish the merge
          </SureButton>}
          <Button busy={attempt.isPending} aria-disabled={cannot || isBusy} title={why ?? "Runs your build and tests on the merged files, in a folder of its own"} onClick={() => cannot || isBusy || withTrust(() => attempt.mutate())}>
            Try it with my checks
          </Button>
          {!onDecided && <SureButton sure="Forget this merge" busy={isBusy} onConfirm={() => drop.mutate(undefined)}>
            Do not merge
          </SureButton>}
          {!onDecided && waits && <span className="text-human">A request waits for these lines. It looks at the merge and tests it before the branch gets it.</span>}
          {left > 0 && <span className="text-fg2">{`${plural(left, "place")} left to decide`}</span>}
        </div>
      </div>
      {dialog}
    </Section>
    </div>
  );
}
