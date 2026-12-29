import { useState } from "react";
import type { BroughtFile, Fit, Project, SafetyAnswer } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { Markdown } from "@/components/Markdown";
import { StatusLabel } from "@/components/Status";
import { errorMessage } from "@/lib/errors";
import { taskPath } from "@/lib/tasks";
import { useDoRequest, useProject } from "@/queries/hooks";
import { useTrustFirst } from "../project/plan/useTrustFirst";

/** So many files of a group are shown before the reader asks for all. */
const FEW = 5;

const changeWord = { new: "new", changed: "changed", deleted: "deleted" } as const;

/** The files of one sort that a merge changes. */
export function Files({ title, files }: { title: string; files: BroughtFile[] }) {
  const [isAll, setAll] = useState(false);
  const shown = isAll ? files : files.slice(0, FEW);
  return (
    <div className="min-w-0">
      <h4 className="text-xs text-fg2">{`${title} · ${files.length}`}</h4>
      <ul>
        {shown.map((f) => (
          <li key={f.path} className="flex min-w-0 flex-wrap gap-x-3">
            <span dir="ltr" className="path min-w-0 flex-1 basis-60 wrap-anywhere">{f.path}</span>
            <span className="shrink-0 text-fg2">{`${changeWord[f.change]}, +${f.added} −${f.removed}`}</span>
          </li>
        ))}
      </ul>
      {files.length > FEW && (
        <Button variant="quiet" aria-expanded={isAll} onClick={() => setAll(!isAll)}>{isAll ? "Show fewer" : `Show all ${files.length}`}</Button>
      )}
    </div>
  );
}

/** What Claude Code said about a merge. */
export function Safety({ safety }: { safety: SafetyAnswer }) {
  return (
    <div className="flex min-w-0 flex-col gap-3">
      <div dir="auto" className="min-w-0 wrap-anywhere"><Markdown text={safety.text} /></div>
      {safety.risks.length > 0 && (
        <ul className="flex min-w-0 flex-col gap-2">
          {safety.risks.map((r, i) => (
            <li key={i} className="flex min-w-0 flex-col">
              <StatusLabel status={r.is_serious ? "failed" : "needs_human"} className="whitespace-normal">
                <span dir="auto" className="wrap-anywhere">{r.words}</span>
              </StatusLabel>
              {r.file && <span dir="ltr" className="path pl-5 wrap-anywhere">{r.file}</span>}
            </li>
          ))}
        </ul>
      )}
      {safety.not_checked.length > 0 && (
        <div>
          <h4 className="text-xs text-fg2">Not looked at</h4>
          <ul className="list-disc pl-5">{safety.not_checked.map((n) => <li key={n} dir="auto" className="wrap-anywhere">{n}</li>)}</ul>
        </div>
      )}
    </div>
  );
}

const fitStatus = { has: "done", missing: "failed", unclear: "needs_human" } as const;

/** Adds a setting in the project that lacks it, as a task there. The user writes the value. */
function AddMissing({ fit }: { fit: Fit }) {
  const project = useProject(fit.project_id);
  return project.data ? <AddIn fit={fit} project={project.data} /> : null;
}

function AddIn({ fit, project }: { fit: Fit; project: Project }) {
  const run = useDoRequest(project.id);
  const { withTrust, dialog } = useTrustFirst(project);
  const request = `Add the setting ${fit.name}. ${fit.words}

It is needed in ${fit.place} of another project. Put it where this project keeps such settings, in the way that the others are written. You do not know its value: write CHANGE_ME in its place, never invent one, and say where the user has to write it.`;
  if (run.data) return <LinkButton to={taskPath(run.data)}>See the task in {project.name}</LinkButton>;
  return (
    <>
      <Button busy={run.isPending} title="A task there writes the name. You write the value." onClick={() => withTrust(() => run.mutate({ request, typed: request, way: "quick" }))}>Add it in {project.name}</Button>
      {run.error && <span role="alert" className="text-failed wrap-anywhere">{errorMessage(run.error)}</span>}
      {dialog}
    </>
  );
}

/** What linked projects have of what a merge needs. Names and places only: nobody read a value. */
export function Fits({ fits }: { fits: Fit[] }) {
  return (
    <ul aria-label="Settings and routes" className="flex min-w-0 flex-col gap-2">
      {fits.map((f) => (
        <li key={`${f.project_id} ${f.name}`} className="flex min-w-0 flex-col items-start gap-1">
          <StatusLabel status={fitStatus[f.state]} className="whitespace-normal"><span className="wrap-anywhere">{f.words}</span></StatusLabel>
          <span dir="ltr" className="path pl-5 wrap-anywhere">{f.there ? `${f.place}, ${f.project}/${f.there}` : f.place}</span>
          {f.state === "missing" && <span className="flex flex-wrap items-center gap-2 pl-5"><AddMissing fit={f} /></span>}
        </li>
      ))}
    </ul>
  );
}
