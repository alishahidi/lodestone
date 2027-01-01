import { useEffect, useState } from "react";
import { Link, useSearchParams } from "react-router";
import type { Instruction, InstructionFrom, ProjectSummary } from "@/bindings";
import { EmptyState, ErrorState, LoadingState } from "@/components/Feedback";
import { Field, Input } from "@/components/Field";
import { Select } from "@/components/Select";
import { Section } from "@/components/Section";
import { cn } from "@/lib/cn";
import { formatUsed } from "@/lib/format";
import { useEffective } from "@/queries/library";

/** So long after the last key the answer is looked up. */
const PAUSE = 250;

const from: Record<InstructionFrom, string> = {
  whole_rule: "rule for every file",
  scoped_rule: "rule for some paths",
  instructions: "instructions in",
  project: "the project's own file",
  lodestone: "written by Lodestone",
};

/** Where a text is from, such as "rule for every file, priority 80". */
export function sourceOf({ from: source, path, priority, by_hand }: Instruction): string {
  const place = source === "instructions" ? ` ${path}` : "";
  const rank = priority === null || priority === undefined ? "" : `, priority ${priority}`;
  return `${from[source]}${place}${rank}${by_hand ? ", changed by hand" : ""}`;
}

/** Longer texts are cut until the user wants all of them. */
const isLong = (text: string) => text.length > 320 || text.split("\n").length > 4;

function Row({ instruction: i, at, itemPath }: { instruction: Instruction; at: number; itemPath: (id: string) => string }) {
  const [whole, setWhole] = useState(false);
  const long = isLong(i.text);
  return (
    <li className="flex min-w-0 flex-col gap-1 border-b border-line py-3">
      <span className="flex min-w-0 items-baseline gap-2">
        <span aria-hidden className="text-fg3">{at}</span>
        <b dir="auto" className="min-w-0 flex-1 wrap-anywhere">{i.name}</b>
        {i.item_id && <Link className="lk shrink-0" aria-label={`Change ${i.name}`} to={itemPath(i.item_id)}>Change</Link>}
      </span>
      <span className="text-xs text-fg2 wrap-anywhere">{sourceOf(i)}</span>
      <p dir="auto" className={cn("wrap-anywhere whitespace-pre-line", long && !whole && "line-clamp-4")}>{i.text}</p>
      {long && (
        <button type="button" className="lk self-start" aria-expanded={whole} aria-label={`${whole ? "Show less of" : "Show all of"} ${i.name}`} onClick={() => setWhole(!whole)}>
          {whole ? "Show less" : "Show all"}
        </button>
      )}
    </li>
  );
}

function List({ projectId, name, path, itemPath }: { projectId: string; name: string; path: string; itemPath: (id: string) => string }) {
  const found = useEffective(projectId, path);
  if (path === "") return <EmptyState text="Write the path of a file. It does not have to be there yet." />;
  if (found.isError) {
    return <ErrorState title="Could not load the instructions" error={found.error} onRetry={() => found.refetch()} />;
  }
  if (!found.data) return <LoadingState as="split" label="Loading the instructions" rows={8} />;
  // About four characters are one token.
  const tokens = Math.ceil(found.data.reduce((sum, i) => sum + i.text.length, 0) / 4);
  return (
    <Section
      title={`For this file in ${name}, Claude Code reads ${found.data.length}, the strongest first`}
      action={<span className="text-fg3">{`about ${formatUsed(tokens)} tokens`}</span>}
    >
      {found.data.length === 0 ? (
        <p className="py-3 text-fg2">Nothing. Neither the library nor the project says anything about this file.</p>
      ) : (
        <ol aria-busy={found.isPlaceholderData}>
          {found.data.map((i, n) => (
            <Row key={`${i.path} ${i.item_id ?? i.name}`} instruction={i} at={n + 1} itemPath={itemPath} />
          ))}
        </ol>
      )}
    </Section>
  );
}

/** Everything that a session is told when it works on one file, the strongest first. */
export function Effective({ projects, itemPath }: { projects: ProjectSummary[]; itemPath: (id: string) => string }) {
  const [params, setParams] = useSearchParams();
  const asked = params.get("project");
  const project = projects.find((p) => p.project.id === asked)?.project ?? projects[0]?.project;
  const [typed, setTyped] = useState(params.get("path") ?? "");
  const [path, setPath] = useState(typed.trim());
  useEffect(() => {
    const timer = setTimeout(() => setPath(typed.trim()), PAUSE);
    return () => clearTimeout(timer);
  }, [typed]);
  if (!project) return <EmptyState text="Add a project first." />;
  const keep = (next: { project: string; path: string }) => setParams(next, { replace: true });
  return (
    <div className="flex max-w-[880px] min-w-0 flex-col gap-6">
      <div className="cols grid-cols-[200px_minmax(0,1fr)] gap-4!">
        <Field label="Project">
          {({ id }) => (
            <Select id={id} value={project.id} options={projects.map(({ project: p }) => ({ value: p.id, label: p.name }))} onChange={(id) => keep({ project: id, path: typed })} />
          )}
        </Field>
        <Field label="File path">
          {({ id }) => (
            <Input
              id={id}
              spellCheck={false}
              autoComplete="off"
              placeholder="src/main/java/InvoiceService.java"
              value={typed}
              onChange={(e) => {
                setTyped(e.target.value);
                keep({ project: project.id, path: e.target.value });
              }}
            />
          )}
        </Field>
      </div>
      <List projectId={project.id} name={project.name} path={path} itemPath={itemPath} />
      <p className="text-fg2">
        This is what the next session gets. Change the path to see rules for some paths come and go. Your own
        instructions in ~/.claude and what Claude Code adds itself are not listed.
      </p>
    </div>
  );
}
