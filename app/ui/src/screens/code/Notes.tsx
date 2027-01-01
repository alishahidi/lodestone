import { useEffect, useRef } from "react";
import type { Project } from "@/bindings";
import { Button } from "@/components/Button";
import { DiffView } from "@/components/DiffView";
import { Textarea } from "@/components/Field";
import { StatusLabel } from "@/components/Status";
import { withLines } from "@/lib/ends";
import { errorMessage, isAppError } from "@/lib/errors";
import { useChangeLines, useIsChanging, useSaveCode, useStopCode } from "@/queries/code";
import { newNoteId, placeOfLines, useCode, type Ask, type Desk, type Note } from "@/stores/code";

const linesWord = (from: number, to: number) => (from === to ? `line ${to}` : `lines ${from} to ${to}`);
const upper = (word: string) => word.charAt(0).toUpperCase() + word.slice(1);

/** A note at its line, with what can be done about it. */
export function NoteCard({ projectId, note, line, onFix }: { projectId: string; note: Note; line: number | null; onFix: (note: Note) => void }) {
  const change = useCode((s) => s.change);
  const remove = () => change(projectId, (desk) => ({ notes: desk.notes.filter((n) => n.id !== note.id) }));
  const isClaude = note.by === "claude";
  return (
    <section aria-label={isClaude ? "Note of Claude Code" : "Your note"} className={isClaude ? "notecard claude" : "notecard"}>
      <p>
        <b>{isClaude ? "Claude Code" : "Your note"}</b>{" "}
        <span className="text-xs text-fg2">{line === null ? "The line is not there any more" : linesWord(line - (note.to - note.from), line)}{note.isSerious ? ", serious" : ""}{note.isSent ? ", given to Claude Code" : ""}</span>
      </p>
      <p dir="auto" className="whitespace-pre-wrap wrap-anywhere">{note.words}</p>
      <div className="flex flex-wrap gap-2">
        {!note.isSent && <Button onClick={() => onFix(note)}>{isClaude ? "Fix it" : "Give it to Claude Code"}</Button>}
        <Button variant="quiet" onClick={remove}>{isClaude ? "It is fine" : "Delete the note"}</Button>
      </div>
    </section>
  );
}

/** What the user wants at the chosen lines: Claude Code writes them now, or the words stay as a note. */
export function LineAsk({ project, ask, text, file, stamp }: { project: Project; ask: Ask; text: string[]; /** The same as it is on the disk. */ file: string; stamp: string }) {
  const change = useCode((s) => s.change);
  const set = (next: Ask | null) => change(project.id, () => ({ ask: next }));
  /** The box goes away, and the keyboard is at the line again. */
  const end = (more: (desk: Desk) => Partial<Desk> = () => ({})) => {
    const line = card.current?.closest(".codeview")?.querySelector<HTMLElement>(`[data-line="${ask.to}"]`);
    change(project.id, (desk) => ({ ...more(desk), ask: null }));
    line?.focus({ preventScroll: true });
  };
  /** Words that were typed stay. */
  const leave = () => (ask.words.trim() || ask.answer ? card.current?.closest(".codeview")?.querySelector<HTMLElement>(`[data-line="${ask.to}"]`)?.focus({ preventScroll: true }) : end());
  const lines = useChangeLines(project.id);
  const isRunning = useIsChanging(project.id);
  const stop = useStopCode(project.id);
  const save = useSaveCode(project.id);
  const box = useRef<HTMLTextAreaElement>(null);
  const card = useRef<HTMLElement>(null);
  useEffect(() => box.current?.focus({ preventScroll: true }), [ask.from, ask.to]);
  const words = ask.words.trim();
  const before = text.slice(ask.from - 1, ask.to);
  const { answer } = ask;
  const isOld = answer !== undefined && answer.stamp !== stamp;
  // The chosen lines can move while the words are typed. The numbers go with them.
  const place = placeOfLines(ask.from, ask.quote, text);
  const isGone = place === null;
  useEffect(() => {
    if (place !== null && place !== ask.from) change(project.id, (desk) => (desk.ask ? { ask: { ...desk.ask, from: place, to: place + ask.quote.length - 1 } } : {}));
  }, [place, ask.from, ask.quote.length, change, project.id]);
  const now = () => words && !isGone && place === ask.from && lines.mutate({ ask, stamp });
  const keep = () => {
    if (!words || isGone) return box.current?.focus();
    end((desk) => ({ notes: [...desk.notes, { id: newNoteId(), path: ask.path, from: ask.from, to: ask.to, quote: text[ask.to - 1] ?? "", words, by: "you" }] }));
  };
  const put = () => {
    if (!answer) return;
    const own = answer.text === "" ? [] : answer.text.replace(/\n$/, "").split("\n");
    // Not a callback of the component: the file is read again first, and it can be gone by then.
    void save.mutateAsync({ path: ask.path, text: withLines(file, ask.from, ask.to, own), stamp, what: "It is in your file." }).then(() => end(), () => {});
  };
  const where = upper(linesWord(ask.from, ask.to));
  const error = [lines.error, save.error].find((e) => e && !(isAppError(e) && e.code === "cancelled"));
  return (
    <section ref={card} aria-label={`${where} of ${ask.path}`} className="notecard" onKeyDown={(e) => e.key === "Escape" && !isRunning && (e.stopPropagation(), leave())}>
      {answer ? (
        <>
          <b>Like this?</b>
          <DiffView label="What would stand there" wraps lines={[...before.map((l) => `-${l}`), ...(answer.text === "" ? [] : answer.text.replace(/\n$/, "").split("\n").map((l) => `+${l}`))]} />
          <p dir="auto" className="wrap-anywhere text-fg2">{answer.why}</p>
          {isOld && <p role="status" className="text-human">The file changed meanwhile. Ask again, so that nothing is lost.</p>}
          <div className="flex flex-wrap gap-2">
            <Button variant="primary" busy={save.isPending} disabled={isOld} onClick={put}>Put it in</Button>
            <Button onClick={() => set({ ...ask, answer: undefined })}>Say it differently</Button>
            <Button variant="quiet" onClick={() => end()}>No</Button>
          </div>
        </>
      ) : (
        <>
          <p className="text-xs text-fg2">{`${where}. Shift and a click on another number takes more lines.`}</p>
          {isGone && <p role="status" className="text-human">These lines changed meanwhile. Choose them again: your words come along.</p>}
          <Textarea ref={box} rows={2} dir="auto" readOnly={isRunning} aria-label="What should change here?" placeholder="What should change here?" value={ask.words} onChange={(e) => set({ ...ask, words: e.target.value })} onKeyDown={(e) => e.key === "Enter" && (e.ctrlKey || e.metaKey) && !isRunning && (e.preventDefault(), now())} />
          {isRunning ? (
            <div className="flex flex-wrap items-center gap-2">
              <StatusLabel status="in_progress">{`Claude Code writes ${linesWord(ask.from, ask.to)}`}</StatusLabel>
              <Button variant="quiet" busy={stop.isPending} onClick={() => stop.mutate()}>Stop</Button>
            </div>
          ) : (
            <div className="flex flex-wrap gap-2">
              <Button variant="primary" disabled={!words || isGone} title="Claude Code writes these lines. You see them before anything changes. It uses a few tokens." onClick={now}>Change it now</Button>
              <Button disabled={!words || isGone} onClick={keep}>Keep as a note</Button>
              <Button variant="quiet" onClick={() => end()}>Cancel</Button>
            </div>
          )}
        </>
      )}
      {error && <p role="alert" className="wrap-anywhere text-failed">{errorMessage(error)}</p>}
    </section>
  );
}
