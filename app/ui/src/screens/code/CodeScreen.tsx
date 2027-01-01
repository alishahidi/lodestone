import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useSearchParams } from "react-router";
import { commands, type Project } from "@/bindings";
import { Button } from "@/components/Button";
import { EmptyState, ErrorState, LoadingState } from "@/components/Feedback";
import { Input } from "@/components/Field";
import { Icon } from "@/components/Icon";
import { Panes } from "@/components/Panes";
import { Segmented } from "@/components/Segmented";
import { StatusLabel } from "@/components/Status";
import { cn } from "@/lib/cn";
import { errorMessage, isAppError } from "@/lib/errors";
import { nameOf } from "@/lib/fileTree";
import { plural } from "@/lib/format";
import { filesOf, fits, linesIn, readPatch, type FilePatch } from "@/lib/patch";
import { useMediaQuery } from "@/lib/useMediaQuery";
import { useCodeFiles, useCodeText, useIsReviewing, useOpenCode, usePutBack, useReview, useStopCode, useTakeOut } from "@/queries/code";
import { useGitLook, useGitNow, useMergeDraft } from "@/queries/git";
import { placeOfNote, useCode, useDesk, type Note } from "@/stores/code";
import { GitBar } from "../project/git/GitBar";
import { MergeToDecide } from "../project/git/MergeToDecide";
import { useTrustFirst } from "../project/plan/useTrustFirst";
import { useBeginTalk } from "../useBeginTalk";
import { CommitForm, Undo, UndoMerge } from "./Commit";
import { EditFile } from "./EditFile";
import { FileList } from "./FileList";
import { FileView } from "./FileView";
import { LineAsk, NoteCard } from "./Notes";

/** A short name for a change, to know whether it is the one that was looked at. */
function nameOfChange(patch: FilePatch | undefined): string {
  let hash = 5381;
  for (const line of patch?.lines ?? []) for (let i = 0; i < line.length; i += 1) hash = (hash * 33) ^ line.charCodeAt(i);
  return `${patch?.lines.length ?? 0} ${hash >>> 0}`;
}

/** Work that is told in words, with the places where the lines are now. */
async function toldOf(projectId: string, notes: Note[]): Promise<string> {
  const texts = new Map(await Promise.all([...new Set(notes.map((n) => n.path))].map(async (path) => [path, await commands.codeRead(projectId, path).then((f) => linesIn(f.text), () => null)] as const)));
  const told = notes.map((n) => {
    const lines = texts.get(n.path);
    const to = lines ? placeOfNote(n, lines) : null;
    if (to === null) return `- ${n.path}, at lines that are not there any more: ${n.words}`;
    return `- ${n.path}:${n.from === n.to ? to : `${to - (n.to - n.from)}-${to}`}: ${n.words}`;
  });
  return [notes.length === 1 ? "Change this in the code:" : "Work through these notes on the code:", ...told].join("\n");
}

/** The code in the user's own folder: what changed or every file, one of them open, and the commit. */
export function CodeScreen({ project }: { project: Project }) {
  const begin = useBeginTalk(project);
  const { id } = project;
  const query = useGitLook(id);
  const now = useGitNow(id).data;
  const merge = useMergeDraft(id);
  const desk = useDesk(id);
  const change = useCode((s) => s.change);
  const { isTogether, isList, isAll, set } = useCode();
  const done = useCode((s) => s.done[id]);
  const setDone = useCode((s) => s.setDone);
  const setLooking = useCode((s) => s.setLooking);
  const taken = useCode((s) => s.taken[id]);
  const setTaken = useCode((s) => s.setTaken);
  const [find, setFind] = useState("");
  const [isMainOpen, setMainOpen] = useState(false);
  const [editing, setEditing] = useState<string | null>(null);
  const every = useCodeFiles(id, isAll);
  const review = useReview(id);
  const isReviewing = useIsReviewing(id);
  const stop = useStopCode(id);
  const takeOut = useTakeOut(id);
  const putBack = usePutBack(id);
  const openIn = useOpenCode(id);
  const { withTrust, dialog } = useTrustFirst(project);
  const isWide = useMediaQuery("(min-width: 1200px)");
  const flow = useRef<HTMLDivElement>(null);

  const look = query.data;
  const patches = useMemo(() => new Map(filesOf(look?.patch ?? "").map((p) => [p.path, p])), [look?.patch]);
  const changed = useMemo(() => new Map((look?.files ?? []).map((f) => [f.path, f])), [look?.files]);
  const paths = useMemo(() => [...changed.keys()].sort(), [changed]);
  const names = useMemo(() => new Map([...patches].map(([path, p]) => [path, nameOfChange(p)])), [patches]);
  const isSeen = (path: string) => changed.has(path) && desk.seen[path] !== undefined && desk.seen[path] === (names.get(path) ?? "");
  // A merge that waits comes first, and then a file that nobody looked at yet.
  const hasMerge = Boolean(merge.data);
  const kept = desk.at !== null && (changed.has(desk.at) || desk.open.includes(desk.at)) ? desk.at : null;
  const at = kept ?? (hasMerge ? null : (paths.find((p) => !isSeen(p)) ?? paths[0] ?? null));
  const file = at === null ? undefined : changed.get(at);
  const patch = at === null ? undefined : patches.get(at);
  const isGone = file?.is_deleted ?? false;
  const text = useCodeText(id, at !== null && !isGone && !file?.is_repository ? at : null, look?.stamp ?? "");
  const lines = useMemo(() => (text.data ? linesIn(text.data.text) : null), [text.data]);
  const read = useMemo(() => (patch && !/^(Binary|old mode|new mode|new file|deleted file)/.test(patch.lines[0] ?? "") ? readPatch(patch) : { lines: [], parts: [] }), [patch]);
  // Lines of an old text around a new change would stand there twice, with wrong numbers.
  const isBetween = (query.isFetching || text.isFetching) && lines !== null && !fits(read.lines, lines);
  useEffect(() => {
    setLooking(id, at ?? undefined);
    return () => setLooking(id, undefined);
  }, [id, at, setLooking]);

  const open = useCallback(
    (path: string) => {
      change(id, (d) => ({ at: path, open: d.open.includes(path) ? d.open : [...d.open, path] }));
      setMainOpen(true);
      setEditing(null);
      flow.current?.scrollTo?.({ top: 0 });
    },
    [change, id],
  );
  // The search leads here with a file. Its name goes from the address, so that another one can be opened.
  const [params, setParams] = useSearchParams();
  const wanted = params.get("file");
  if (wanted && !isMainOpen) setMainOpen(true);
  if (wanted && editing !== null) setEditing(null);
  useEffect(() => {
    if (!wanted) return;
    change(id, (d) => ({ at: wanted, open: d.open.includes(wanted) ? d.open : [...d.open, wanted] }));
    setParams({}, { replace: true });
  }, [wanted, change, id, setParams]);
  const close = (path: string) => change(id, (d) => ({ open: d.open.filter((p) => p !== path), at: d.at === path ? (d.open.filter((p) => p !== path).at(-1) ?? null) : d.at }));
  const seen = () => {
    if (at === null) return;
    const isNow = isSeen(at);
    change(id, (d) => ({ seen: Object.fromEntries(Object.entries({ ...d.seen, [at]: isNow ? "" : (names.get(at) ?? "") }).filter(([p, name]) => name !== "" && changed.has(p))) }));
    const next = isNow ? undefined : paths.find((p) => p !== at && !isSeen(p));
    if (next) open(next);
  };
  /** The next change, over the end of a file into the next one. */
  const next = useCallback(
    (step: 1 | -1) => {
      const box = flow.current;
      if (!box || at === null) return;
      const top = box.getBoundingClientRect().top + 48;
      const all = [...box.querySelectorAll<HTMLElement>("[data-part]")].map((el) => el.getBoundingClientRect().top - top);
      const to = step > 0 ? all.find((y) => y > 6) : all.findLast((y) => y < -6);
      const isAtEnd = step > 0 && box.scrollTop + box.clientHeight >= box.scrollHeight - 2;
      if (to !== undefined && !isAtEnd) return box.scrollBy({ top: to, behavior: "smooth" });
      const other = paths[(paths.indexOf(at) + step + paths.length) % paths.length];
      if (other && other !== at) open(other);
    },
    [at, open, paths],
  );
  useEffect(() => {
    const keys = (e: KeyboardEvent) => {
      if (e.key !== "F7") return;
      e.preventDefault();
      next(e.shiftKey ? -1 : 1);
    };
    window.addEventListener("keydown", keys);
    return () => window.removeEventListener("keydown", keys);
  }, [next]);

  if (query.isError && !look) return <div className="p-6"><ErrorState title="Could not read your changes" error={query.error} onRetry={() => void query.refetch()} /></div>;
  if (!look) return <div className="p-6"><LoadingState as="split" label="Reading your changes" rows={6} /></div>;

  /** Words for Claude Code begin a talk, as if they were typed in the box. */
  const give = async (notes: Note[]) => {
    const told = await toldOf(id, notes);
    change(id, (d) => ({ notes: d.notes.map((n) => (notes.some((one) => one.id === n.id) ? { ...n, isSent: true } : n)) }));
    begin(told);
  };
  const waiting = desk.notes.filter((n) => n.by === "you" && !n.isSent);
  // A file that may hold secrets goes in only when the user ticked it with what is in it now.
  const mayHoldSecrets = (path: string) => changed.get(path)?.may_hold_secrets ?? false;
  // Git shows nothing of what is in a binary file, and a long patch is cut: then the whole folder has to be as it was.
  const nameNow = (path: string) => (!look.cut && patches.get(path)?.lines[0]?.startsWith("@@") ? (names.get(path) ?? "") : look.stamp);
  const isTicked = (path: string) => !changed.get(path)?.is_repository && (mayHoldSecrets(path) ? taken?.[path] === nameNow(path) : !desk.left.includes(path));
  const tick = (all: string[], on: boolean) => {
    const secrets = all.filter(mayHoldSecrets);
    const others = all.filter((p) => !mayHoldSecrets(p));
    if (secrets.length > 0) setTaken(id, Object.fromEntries([...Object.entries(taken ?? {}).filter(([p]) => !secrets.includes(p)), ...(on ? secrets.map((p) => [p, nameNow(p)] as const) : [])]));
    if (others.length > 0) change(id, (d) => ({ left: on ? d.left.filter((p) => !others.includes(p)) : [...new Set([...d.left, ...others])] }));
  };
  const ticked = paths.filter((p) => changed.has(p) && isTicked(p));
  const list = isAll ? [...new Set([...(every.data?.paths ?? []), ...paths])].sort() : paths;
  const undo = now?.undoable_merge ? <UndoMerge project={project} commit={now.undoable_merge} subject={look.style[0]} /> : now?.undoable ? <Undo project={project} commit={now.undoable} subject={look.style[0]} /> : null;

  const left = (
    <>
      <div className="flex shrink-0 flex-wrap items-center gap-2 p-3 pb-2">
        <Segmented label="Which files" value={isAll ? "all" : "changes"} onChange={(v) => set({ isAll: v === "all" })} options={[{ value: "changes", label: `Changes ${look.files.length}` }, { value: "all", label: "All" }]} />
        <Button className="ml-auto" variant="quiet" iconOnly aria-label={isList ? "Show folders" : "Show a list"} title={isList ? "Show folders" : "Show a list"} onClick={() => set({ isList: !isList })}><Icon name={isList ? "tree" : "list"} /></Button>
        <Input type="search" className="basis-full" aria-label="Find a file" placeholder="Find a file" value={find} onChange={(e) => setFind(e.target.value)} />
      </div>
      <div className="scroll flex-1 pb-2">
        {merge.data && (
          <button type="button" aria-current={at === null} className={cn("filerow w-full px-3 text-human", at === null && "on")} onClick={() => (change(id, () => ({ at: null })), setMainOpen(true))}>
            <Icon name="git" />A merge waits for you
          </button>
        )}
        {isAll && every.isError && !every.data && <div className="p-3"><ErrorState title="Could not read the files" error={every.error} onRetry={() => void every.refetch()} /></div>}
        {isAll && every.isPending ? <div className="p-3"><LoadingState label="Reading the files" rows={6} /></div> : list.length === 0 && !find ? (
          <p className="p-3 text-fg2">Everything is committed. Changes in your folder show here.</p>
        ) : (
          <FileList
            paths={list}
            find={find}
            isList={isList}
            label={isAll ? "Every file" : "Files that are not committed"}
            rows={{ changed, patches, at, isTicked, isSeen, onOpen: open, notesOf: (path) => desk.notes.filter((n) => n.path === path && !n.isSent).length, onTick: tick }}
          />
        )}
        {isAll && every.data?.cut && <p className="p-3 text-fg2">This project has more files than are shown here.</p>}
      </div>
      {(look.files.length > 0 || undo) && (
        <div className="scroll commitbox flex flex-col gap-3">
          {look.files.length > 0 && <CommitForm project={project} look={look} paths={ticked} secrets={ticked.filter(mayHoldSecrets)} onCommitted={() => setTaken(id, {})} shared={now?.is_shared ? (now.branch ?? null) : null} />}
          {undo}
        </div>
      )}
    </>
  );

  const isSecret = text.data?.is_secret ?? false;
  const cannotEdit = at === null || isGone || file?.is_repository ? "There is no text to change" : isSecret ? "It may hold secrets. Change it in your editor" : text.isError ? "It cannot be read here" : undefined;
  const isEditing = editing === at && at !== null && text.data !== undefined && !cannotEdit;
  const isOne = isTogether || !isWide || !file || file.is_new || file.is_deleted;
  const mine = desk.notes.filter((n) => n.path === at);
  const placed = mine.map((note) => ({ note, line: placeOfNote(note, lines ?? []) }));
  const ask = desk.ask?.path === at ? desk.ask : null;
  const under = (line: number) => (
    <>
      {placed.filter((p) => p.line === line).map(({ note }) => <NoteCard key={note.id} projectId={id} note={note} line={line} onFix={(n) => void give([n])} />)}
      {ask?.to === line && lines && text.data && <LineAsk project={project} ask={ask} text={lines} file={text.data.text} stamp={text.data.stamp} />}
    </>
  );
  const choose = (from: number, to: number) => {
    if (cannotEdit) return;
    const isSame = ask?.from === from && ask.to === to;
    // A second click on the same line takes the choice back, as long as nothing was written.
    if (isSame && !ask.words.trim()) return change(id, () => ({ ask: null }));
    change(id, (d) => ({ ask: { path: at ?? "", from, to, quote: (lines ?? []).slice(from - 1, to), words: d.ask?.path === at ? (d.ask?.words ?? "") : "" } }));
  };
  const tabs = at !== null && !desk.open.includes(at) ? [...desk.open, at] : desk.open;
  const said = patch && read.lines.length === 0 ? patch.lines : [];

  const main =
    at === null ? (
      <div className="scroll flex-1 p-4">
        {merge.isError ? <ErrorState title="Could not read the merge" error={merge.error} onRetry={() => void merge.refetch()} /> : merge.data ? <MergeToDecide key={merge.data.ours + merge.data.theirs} project={project} draft={merge.data} /> : <EmptyState text="Everything is committed. Under All you can read every file of the project." />}
      </div>
    ) : (
      <>
        <div className="filetabs" role="group" aria-label="Open files">
          {tabs.map((path) => (
            <span key={path} className={cn(path === at && "on")}>
              <button type="button" title={path} aria-pressed={path === at} onClick={() => open(path)}>{nameOf(path)}{desk.edits[path] && <span className="text-human" title="Typed and not saved"> *</span>}</button>
              {desk.open.includes(path) && <button type="button" aria-label={`Close ${nameOf(path)}`} onClick={() => close(path)}><Icon name="x" /></button>}
            </span>
          ))}
        </div>
        <div className="flex min-w-0 shrink-0 flex-wrap items-center gap-2 border-b border-line px-3 py-1.5">
          <h2 dir="ltr" className="path min-w-24 flex-1 truncate" title={at}>{at}</h2>
          {patch && <span className="text-xs text-fg2">{`+${patch.added} -${patch.removed}`}</span>}
          {file && !isEditing && (
            <>
              <span className="flex">
                <Button variant="quiet" iconOnly aria-label="The change before" title="The change before, Shift+F7" onClick={() => next(-1)}><Icon name="up" /></Button>
                <Button variant="quiet" iconOnly aria-label="Next change" title="Next change, F7" onClick={() => next(1)}><Icon name="down" /></Button>
              </span>
              {isWide && !file.is_new && !file.is_deleted && <Segmented label="How the change is shown" value={isTogether ? "one" : "two"} onChange={(v) => set({ isTogether: v === "one" })} options={[{ value: "two", label: "Side by side" }, { value: "one", label: "Together" }]} />}
            </>
          )}
          <Button iconOnly={!isWide} aria-label="Open in your editor" title="Open in your editor" busy={openIn.isPending} disabled={isGone} onClick={() => openIn.mutate({ path: at, line: ask?.from ?? read.parts[0]?.new_from ?? null })}><Icon name="right" />{isWide && "Editor"}</Button>
          {!isEditing && <Button disabled={cannotEdit !== undefined} why={cannotEdit} onClick={() => setEditing(at)}><Icon name="edit" />Edit</Button>}
          {file && !isEditing && <Button onClick={seen}><Icon name={isSeen(at) ? "undo" : "eye"} />{isSeen(at) ? "Not looked at" : "Looked at, next"}</Button>}
        </div>
        {openIn.error && <p role="alert" className="px-3 py-2 text-failed wrap-anywhere">{errorMessage(openIn.error)}</p>}
        {isEditing && text.data ? (
          <EditFile key={at} projectId={id} file={text.data} onEnd={() => setEditing(null)} />
        ) : (
          <div ref={flow} className="scroll flex-1" tabIndex={0} role="region" aria-label={file ? `Change of ${at}` : `Text of ${at}`}>
            {desk.edits[at] && <p className="flex flex-wrap items-center gap-2 px-3 py-2 text-human">You typed something here that is not saved.<Button onClick={() => setEditing(at)}>Go on with it</Button></p>}
            {placed.filter((p) => p.line === null && (lines !== null || isGone)).map(({ note }) => <NoteCard key={note.id} projectId={id} note={note} line={null} onFix={(n) => void give([n])} />)}
            {file?.is_repository && <p className="p-3 text-fg2">This is a repository of its own. It cannot be committed here.</p>}
            {file && !patch && !file.is_repository && <p className="p-3 text-fg2">{look.cut ? "This change is too long to show here. Look at it in your editor." : "Git shows no lines for this file."}</p>}
            {said.length > 0 && <p className="p-3 text-fg2 wrap-anywhere">{said.join(". ")}</p>}
            {!file && text.isPending && <div className="p-3"><LoadingState label="Reading the file" rows={8} /></div>}
            {!file && text.isError && <div className="p-3"><ErrorState title="Could not read this file" error={text.error} onRetry={() => void text.refetch()} /></div>}
            {(read.lines.length > 0 || (!file && lines)) && (
              <FileView
                key={at}
                path={at}
                lines={read.lines}
                parts={read.parts}
                text={isBetween ? null : lines}
                isTogether={isOne}
                chosen={ask}
                onChoose={choose}
                under={under}
                notedLines={[...placed.flatMap((p) => p.line ?? []), ...(ask ? [ask.to] : [])]}
                onTakeOut={file ? (part) => withTrust(() => takeOut.mutate({ path: at, part, stamp: look.stamp })) : undefined}
                cannotTakeOut={takeOut.isPending ? "One part is being taken out" : isSecret ? "It may hold secrets. Change it in your editor" : undefined}
              />
            )}
          </div>
        )}
      </>
    );

  const count = paths.filter(isSeen).length;
  const problem = [takeOut.error, putBack.error, review.error].find((e) => e && !(isAppError(e) && e.code === "cancelled"));
  return (
    <div className="place">
      <div className="placehead">
        <h1 className="font-bold">Code</h1>
        <span dir="auto" className="min-w-0 truncate text-fg2">{project.name}</span>
        <span className="ml-auto flex min-w-0 flex-wrap items-center justify-end gap-2">
          {look.files.length > 0 && <span className="text-xs text-fg2">{`${count} of ${look.files.length} looked at`}</span>}
          {waiting.length > 0 && <Button variant="primary" onClick={() => void give(waiting)}>{`Give ${plural(waiting.length, "note")} to Claude Code`}</Button>}
          {isReviewing ? (
            <>
              <StatusLabel status="in_progress">Claude Code reads your change</StatusLabel>
              <Button variant="quiet" busy={stop.isPending} onClick={() => stop.mutate()}>Stop</Button>
            </>
          ) : (
            <Button disabled={look.files.length === 0} why={look.files.length === 0 && "Nothing is changed"} title="It reads the change and the files around it, and puts notes at the lines. It uses tokens." onClick={() => withTrust(() => review.mutate())}><Icon name="eye" />Let Claude Code review it</Button>
          )}
        </span>
      </div>
      <GitBar key={id} project={project} isCode isFlat />
      {(done || problem || desk.review) && (
        <div className="flex shrink-0 flex-col gap-1 border-b border-line px-4 py-2">
          {done && (
            <p role="status" className="flex min-w-0 flex-wrap items-center gap-2">
              <Icon name="check" className="text-done" />
              <span className="min-w-0 wrap-anywhere">{`${done.what} ${done.path}`}</span>
              <Button busy={putBack.isPending} onClick={() => putBack.mutate(done)}><Icon name="undo" />Undo</Button>
              <Button variant="quiet" iconOnly aria-label="Close this message" onClick={() => setDone(id, undefined)}><Icon name="x" /></Button>
            </p>
          )}
          {problem && <p role="alert" className="wrap-anywhere text-failed">{errorMessage(problem)}</p>}
          {desk.review && (
            <p className="flex min-w-0 items-start gap-2">
              <span dir="auto" className="min-w-0 flex-1 wrap-anywhere"><b>Claude Code:</b> {desk.review} {desk.notes.some((n) => n.by === "claude" && !n.isSent) ? `${plural(desk.notes.filter((n) => n.by === "claude" && !n.isSent).length, "note")} at the lines.` : "No open note."}</span>
              <Button variant="quiet" iconOnly aria-label="Close what Claude Code said" onClick={() => change(id, () => ({ review: null }))}><Icon name="x" /></Button>
            </p>
          )}
        </div>
      )}
      <Panes name="code" left={left} leftLabel="Files" main={main} mainLabel={at ? nameOf(at) : "Merge"} isMainOpen={isMainOpen} onBack={() => setMainOpen(false)} />
      {dialog}
    </div>
  );
}
