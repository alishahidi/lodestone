import { useNavigate } from "react-router";
import type { LookFinding, Project, ProjectLook } from "@/bindings";
import { Button } from "@/components/Button";
import { ErrorState } from "@/components/Feedback";
import { Section } from "@/components/Section";
import { StatusLabel } from "@/components/Status";
import { errorMessage } from "@/lib/errors";
import { formatRelative } from "@/lib/format";
import { useProjectSettings } from "@/queries/hooks";
import { useLastLook, useLook, useStopLook } from "@/queries/look";
import { useLater } from "@/stores/later";
import { useTrustFirst } from "./plan/useTrustFirst";

/** Under which name "Not now" is remembered. */
const lookId = (projectId: string) => `look/${projectId}`;

/** One thing that was found, with a button that puts it right. */
function Finding({ project, finding: { text, output, stops, fix } }: { project: Project; finding: LookFinding }) {
  const navigate = useNavigate();
  const change = useProjectSettings(project);
  const copied = project.settings.copied_files ?? [];
  const isDone = (fix.kind === "copy_file" && copied.includes(fix.file)) || (fix.kind === "drop_file" && !copied.includes(fix.file));
  return (
    <li className="li flex-col items-stretch!">
      <div className="flex min-w-0 flex-wrap items-center gap-x-4 gap-y-2">
        <StatusLabel status={isDone ? "done" : stops ? "failed" : "needs_human"}>{isDone ? "Put right" : stops ? "In the way" : "Look at this"}</StatusLabel>
        <p className="min-w-0 flex-1 basis-60 wrap-anywhere">{text}</p>
        {fix.kind === "copy_file" && !isDone && (
          <Button aria-label={`Copy ${fix.file} to each task`} onClick={() => change.mutate(({ copied_files = [] }) => ({ copied_files: [...new Set([...copied_files, fix.file])] }))}>
            Copy it to each task
          </Button>
        )}
        {fix.kind === "drop_file" && !isDone && (
          <Button aria-label={`Do not copy ${fix.file}`} onClick={() => change.mutate(({ copied_files = [] }) => ({ copied_files: copied_files.filter((f) => f !== fix.file) }))}>
            Do not copy it
          </Button>
        )}
        {fix.kind === "commands" && <Button onClick={() => navigate(`/p/${project.id}/settings`)}>Change the commands</Button>}
      </div>
      {change.isError && (
        <p role="alert" className="text-xs text-failed">
          It was not changed. {errorMessage(change.error)}
        </p>
      )}
      {output && (
        <pre className="code" tabIndex={0} role="region" aria-label="What the command said">
          {output}
        </pre>
      )}
    </li>
  );
}

function summary({ findings, checks, looked_at }: ProjectLook): string {
  const when = `Checked ${formatRelative(looked_at)}`;
  if (findings.length === 0) return `${when}. ${checks.length > 0 ? "Its commands work in a new folder, so tasks can start." : "Nothing is in the way."}`;
  const stops = findings.filter((f) => f.stops).length;
  return `${when}. ${stops > 0 ? "Tasks would fail before this is right." : "Tasks can start. These may help."}`;
}

/** Whether tasks can work in the project, found out without tokens. With `canSkip` it goes away when all is well or the user does not want it. */
export function ReadyCheck({ project, canSkip = false }: { project: Project; canSkip?: boolean }) {
  const last = useLastLook(project.id);
  const look = useLook(project.id);
  const stop = useStopLook(project.id);
  const trust = useTrustFirst(project);
  const isSkipped = useLater((s) => s.plans.includes(lookId(project.id)));
  const skip = useLater((s) => s.sayLater);
  const seen = last.data?.look;
  // What the user has just asked for is said, also when all is well.
  const isFine = seen && seen.findings.length === 0 && !look.isSuccess;
  if (canSkip && !last.isLooking && !look.isError && (!last.data || isSkipped || isFine)) return null;
  const start = () => !last.isLooking && trust.withTrust(() => look.mutate());
  return (
    <Section title="Is this project ready for tasks?">
      <div className="flex min-w-0 flex-col gap-3 py-3">
        {last.isError && <ErrorState title="Could not read the last check" error={last.error} onRetry={() => void last.refetch()} />}
        <p role="status" className="text-fg2">
          {last.isLooking
            ? "Its commands run in a folder of their own. This can take some minutes."
            : seen
              ? summary(seen)
              : "Lodestone can try its commands in a new folder, and look for files that a task would miss. That uses no tokens and changes nothing in your folder."}
        </p>
        {!last.isLooking && seen && seen.findings.length > 0 && (
          <ul>
            {seen.findings.map((f) => (
              <Finding key={f.text} project={project} finding={f} />
            ))}
          </ul>
        )}
        {look.isError && !last.isLooking && (
          <p role="alert" className="text-xs text-failed wrap-anywhere">
            {errorMessage(look.error)}
          </p>
        )}
        <div className="flex flex-wrap items-center gap-2">
          {last.isLooking ? (
            <Button onClick={() => stop.mutate()}>Stop the check</Button>
          ) : (
            <Button onClick={start}>
              {seen ? "Check again" : "Check the project"}
            </Button>
          )}
          {canSkip && !last.isLooking && (
            <Button variant="quiet" onClick={() => skip(lookId(project.id))}>
              Not now
            </Button>
          )}
        </div>
        {trust.dialog}
      </div>
    </Section>
  );
}
