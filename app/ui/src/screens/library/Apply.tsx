import { useState } from "react";
import { useSearchParams } from "react-router";
import { toast } from "sonner";
import type { LibraryFileState, ProjectLibraryState } from "@/bindings";
import { Button } from "@/components/Button";
import { SectionEmpty, Section } from "@/components/Section";
import { StatusLabel } from "@/components/Status";
import { cn } from "@/lib/cn";
import { formatRelative, plural } from "@/lib/format";
import { useApplyLibrary, useUndoLibrary, type ApplyResult } from "@/queries/library";
import { FileDiff } from "./FileDiff";
import { fileWords, hasChanges, isByHand, syncOf } from "./states";

/** The files where the library wins over what somebody wrote, by project. */
type Replace = Record<string, string[] | undefined>;

/** Says what undoing did, also what it did not. */
function useSayUndo() {
  const undo = useUndoLibrary();
  return {
    isPending: undo.isPending,
    run: (projects: ProjectLibraryState[], done?: () => void) =>
      undo.mutate(projects, {
        onSuccess: (results) => {
          for (const { name, left, error } of results) {
            if (error) toast.error(`${name}: ${error}`);
            else if (left.length > 0) toast.warning(`${name}: ${left.join(", ")} changed since, so it stays.`);
          }
          const back = results.filter((r) => !r.error).length;
          if (back > 0) toast.success(`${plural(back, "project")} as before.`);
          done?.();
          // The button that was pressed goes away with what it undid.
          document.getElementById("main")?.focus();
        },
      }),
  };
}

/** What came of applying it, with the way back. It stays until something else is applied. */
export function Result({ results, projects, onUndone }: {
  results: ApplyResult[];
  projects: ProjectLibraryState[];
  onUndone: () => void;
}) {
  const undo = useSayUndo();
  const done = results.filter((r) => !r.error);
  const failed = results.filter((r) => r.error);
  const files = done.reduce((sum, r) => sum + r.files.length, 0);
  const written = projects.filter((p) => p.undo && done.some((r) => r.projectId === p.project_id && r.files.length > 0));
  return (
    <div className="flex min-w-0 flex-col gap-2" role="status">
      {done.length > 0 && (
        <div className="band bg-add!">
          <StatusLabel status="done">Library applied</StatusLabel>
          <span className="min-w-0 flex-1">
            {`${plural(files, "file")} in ${plural(done.length, "project")}. `}
            {done.some((r) => r.backup) && "Copies of what was there are in .lodestone/backups in each project."}
          </span>
          {written.length > 0 && (
            <Button busy={undo.isPending} onClick={() => undo.run(written, onUndone)}>
              Undo
            </Button>
          )}
        </div>
      )}
      {failed.map((r) => (
        <div key={r.projectId} className="band">
          <StatusLabel status="failed">{r.name}</StatusLabel>
          <span className="min-w-0 flex-1">{r.error}</span>
        </div>
      ))}
    </div>
  );
}

/** Files that other people do not get yet. Sessions of Lodestone get the library without them. */
export function ToCommit({ project: { uncommitted, ignored, name } }: { project: ProjectLibraryState }) {
  const toCommit = uncommitted.filter((f) => !ignored.includes(f));
  return (
    <>
      {toCommit.length > 0 && (
        <p className="wrap-anywhere text-fg2">
          <b>{`Commit ${plural(toCommit.length, "file")} in ${name}.`}</b>
          {` Other people get ${toCommit.join(", ")} only then.`}
        </p>
      )}
      {ignored.length > 0 && (
        <p className="wrap-anywhere text-fg2">
          <b>Git ignores {ignored.join(", ")}.</b> Nobody else gets {ignored.length === 1 ? "it" : "them"} until that changes in .gitignore.
        </p>
      )}
    </>
  );
}

/** A file in a list, with what applying does to it. */
export function FileRow({ file, replaced, open, onOpen }: { file: LibraryFileState; replaced: boolean; open: boolean; onOpen: () => void }) {
  return (
    <li>
      <button type="button" className={cn("rowbtn block p-2", open && "on")} aria-current={open || undefined} title={file.path} onClick={onOpen}>
        {/* The end of a path says more than its beginning. */}
        <span dir="auto" className="block truncate [direction:rtl] text-left">
          <bdi>{file.path}</bdi>
        </span>
        <span dir="auto" className="block truncate text-xs text-fg3">{fileWords(file, replaced)}</span>
      </button>
    </li>
  );
}

function OpenFile({ project, file, replaced, onReplace }: {
  project: ProjectLibraryState;
  file: LibraryFileState;
  replaced: boolean;
  onReplace: (on: boolean) => void;
}) {
  return (
    <section className="flex min-w-0 flex-col gap-2" aria-label={file.path}>
      <div className="hd">
        <h2 dir="auto" className="min-w-0 truncate" title={file.path}>
          {file.path}
        </h2>
      </div>
      {isByHand(file) && (
        <label className="ck">
          <input type="checkbox" checked={replaced} onChange={(e) => onReplace(e.target.checked)} />
          <span>
            {file.state === "yours" ? "Replace the project's own text" : "Replace what was changed by hand"}
            <span className="block text-xs text-fg3">
              {replaced ? "A copy is kept before it is replaced." : "The file stays as it is. This is what would change."}
            </span>
          </span>
        </label>
      )}
      {file.state === "refused" ? (
        <p className="py-2 text-fg2">{file.why ?? "Lodestone cannot use this file, so it stays as it is."}</p>
      ) : (
        <FileDiff project={project} file={file} show={isByHand(file) ? "replace" : "apply"} />
      )}
    </section>
  );
}

/** Shows what the library changes in each project, and writes it. */
export function Apply({ projects }: { projects: ProjectLibraryState[] }) {
  const [params, setParams] = useSearchParams();
  /** The projects that the user ticked. None at first: nobody should write into a project by accident. */
  const [ticked, setTicked] = useState<string[]>([]);
  const [replace, setReplace] = useState<Replace>({});
  const [path, setPath] = useState<string | null>(null);
  const [results, setResults] = useState<ApplyResult[] | null>(null);
  const apply = useApplyLibrary();
  const undo = useSayUndo();

  const replacedIn = (p: ProjectLibraryState) => (replace[p.project_id] ?? []).filter((f) => p.files.some((x) => x.path === f && isByHand(x)));
  const canApply = (p: ProjectLibraryState) => hasChanges(p) || replacedIn(p).length > 0;
  const chosen = projects.filter((p) => canApply(p) && ticked.includes(p.project_id));
  const shown = projects.find((p) => p.project_id === params.get("project")) ?? projects.find(canApply) ?? projects[0];
  if (!shown) return null;
  // What changes first: that is what the user came for.
  const files = [...shown.files].sort((a, b) => Number(a.state === "same") - Number(b.state === "same"));
  const file = files.find((f) => f.path === path) ?? files[0];
  const isReplaced = (f: LibraryFileState) => replacedIn(shown).includes(f.path);

  const flip = (id: string, on: boolean) => setTicked(on ? [...new Set([...ticked, id])] : ticked.filter((p) => p !== id));
  const setReplaced = (f: string, on: boolean) => {
    const before = replace[shown.project_id] ?? [];
    setReplace({ ...replace, [shown.project_id]: on ? [...before, f] : before.filter((x) => x !== f) });
    if (on) flip(shown.project_id, true);
  };
  const run = () => {
    if (apply.isPending || chosen.length === 0) return;
    // The project that is open stays open, also when it has no changes any more.
    setParams({ project: shown.project_id }, { replace: true });
    apply.mutate(
      chosen.map((project) => ({ project, replace: replacedIn(project) })),
      {
        onSuccess: (done) => {
          setResults(done);
          // One that failed keeps what was chosen for it.
          const failed = done.filter((r) => r.error).map((r) => r.projectId);
          setTicked(failed);
          setReplace(Object.fromEntries(Object.entries(replace).filter(([id]) => failed.includes(id))));
        },
      },
    );
  };

  const button = !projects.some(canApply) ? "Nothing to apply" : chosen.length === 0 ? "Choose a project first" : `Apply to ${plural(chosen.length, "project")}`;
  const countOf = (p: ProjectLibraryState) => p.files.filter((f) => f.changes).length + replacedIn(p).length;
  return (
    <div className="flex min-w-0 flex-col gap-4">
      <div className="flex min-w-0 flex-wrap items-start gap-x-4 gap-y-2">
        <div className="min-w-0 flex-1 basis-80">
          <p><b>You normally do not need this.</b> Lodestone&apos;s sessions get the library by themselves, without any file in your projects.</p>
          <ul className="list-disc pl-5 text-fg2">
            <li>It writes the library as files, such as CLAUDE.md and .claude/rules, into the projects that you tick. Use it only for people who open Claude Code there without Lodestone.</li>
            <li>What somebody wrote there stays. Choose a project to see each file before you write it.</li>
            <li>To take it back, press &quot;Undo&quot;, or later &quot;Undo the last time&quot; at the project. Copies are in .lodestone/backups there.</li>
          </ul>
        </div>
        <Button variant="primary" busy={apply.isPending} aria-disabled={chosen.length === 0} onClick={run}>
          {button}
        </Button>
      </div>
      {chosen.length > 0 && (
        <p role="status">{`This writes into ${chosen.map((p) => `${p.name} (${plural(countOf(p), "file")})`).join(", ")}.`}</p>
      )}
      {results && <Result results={results} projects={projects} onUndone={() => setResults(null)} />}
      <div className="grid grid-cols-[208px_minmax(180px,300px)_minmax(0,1fr)] items-start gap-6 max-[1100px]:grid-cols-[176px_minmax(160px,220px)_minmax(0,1fr)] max-[1100px]:gap-4 max-[760px]:grid-cols-1">
        <Section
          title="Projects"
          action={
            <Button variant="quiet" onClick={() => setTicked(projects.map((p) => p.project_id))}>
              All
            </Button>
          }
        >
          <ul>
            {projects.map((p) => {
              const changes = countOf(p);
              const open = p.project_id === shown.project_id;
              return (
                <li key={p.project_id} className={cn("li gap-0! py-0!", open && "picked")}>
                  <label className="ck px-2">
                    <input
                      type="checkbox"
                      aria-label={`Apply to ${p.name}`}
                      checked={chosen.includes(p)}
                      disabled={!canApply(p)}
                      onChange={(e) => flip(p.project_id, e.target.checked)}
                    />
                  </label>
                  <button
                    type="button"
                    className="flex min-h-10 min-w-0 flex-1 cursor-pointer items-center gap-2 pr-2 text-left"
                    aria-current={open || undefined}
                    onClick={() => {
                      setPath(null);
                      setParams({ project: p.project_id }, { replace: true });
                    }}
                  >
                    <span className="min-w-0 flex-1 truncate">{p.name}</span>
                    <span className="text-xs text-fg3">{changes > 0 ? plural(changes, "file") : syncOf(p).word}</span>
                  </button>
                </li>
              );
            })}
          </ul>
        </Section>
        <Section title={`Files in ${shown.name}`}>
          {/* Above the files: below a long list nobody finds it. */}
          {shown.undo && (
            <div className="flex flex-wrap items-center gap-x-3 gap-y-1 py-2 text-xs text-fg3">
              {`Applied ${formatRelative(shown.undo.at)}`}
              <Button busy={undo.isPending} onClick={() => undo.run([shown])}>
                Undo the last time
              </Button>
            </div>
          )}
          {shown.error ? (
            <SectionEmpty>{shown.error}</SectionEmpty>
          ) : files.length === 0 ? (
            <SectionEmpty>The library has nothing for this project.</SectionEmpty>
          ) : (
            <ul className="beside">
              {files.map((f) => (
                <FileRow key={f.path} file={f} replaced={isReplaced(f)} open={f === file} onOpen={() => setPath(f.path)} />
              ))}
            </ul>
          )}
        </Section>
        <div className="flex min-w-0 flex-col gap-4">
          {shown.notes.map((note) => (
            <p key={note} className="wrap-anywhere text-fg2">
              {note}
            </p>
          ))}
          <ToCommit project={shown} />
          {file && (
            <OpenFile
              key={`${shown.project_id} ${file.path}`}
              project={shown}
              file={file}
              replaced={isReplaced(file)}
              onReplace={(on) => setReplaced(file.path, on)}
            />
          )}
        </div>
      </div>
    </div>
  );
}
