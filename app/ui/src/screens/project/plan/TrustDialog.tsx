import type { Project } from "@/bindings";
import { Button } from "@/components/Button";
import { Dialog } from "@/components/Dialog";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { errorMessage } from "@/lib/errors";
import { useTrustInfo, useTrustProject } from "@/queries/hooks";

/** What the project brings along, so that the answer is not a guess. */
function WhatRuns({ projectId }: { projectId: string }) {
  const info = useTrustInfo(projectId);
  if (!info.data) {
    if (!info.isError) return <LoadingState label="Looking at the project" rows={2} />;
    return <ErrorState title="Could not look at the project" error={info.error} onRetry={() => info.refetch()} />;
  }
  const { commands, copied_files, claude_settings, dev_server, prompts } = info.data;
  return (
    <div className="flex min-w-0 flex-col gap-2">
      {commands.length > 0 ? (
        <>
          <p>These commands set up and check every task:</p>
          <ul className="flex flex-col gap-1">
            {commands.map((line) => (
              <li key={line}>
                <code>{line}</code>
              </li>
            ))}
          </ul>
        </>
      ) : (
        <p>No build, test or lint command was found. Claude Code can still run commands of its own.</p>
      )}
      {dev_server && (
        <p>
          For pictures of the screens it is started with <code>{dev_server}</code>
        </p>
      )}
      {copied_files.length > 0 && (
        <p>
          Each task gets a copy of these files of yours: {copied_files.map((f, i) => <span key={f}>{i > 0 && ", "}<code>{f}</code></span>)}. Claude Code may not open them.
        </p>
      )}
      {claude_settings && <p>The project has its own Claude Code settings. They can start programs too.</p>}
      {prompts.length > 0 && <p>The project replaces what Lodestone tells Claude Code: {prompts.join(", ")}.</p>}
    </div>
  );
}

/** Asks once, before anything of a project runs. Mount it only while it is open. */
export function TrustDialog({
  project,
  more = false,
  onTrusted,
  onClose,
}: {
  project: Project;
  /** Another project is asked about after this one. */
  more?: boolean;
  onTrusted: () => void;
  onClose: () => void;
}) {
  const trust = useTrustProject(project.id);
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      busy={trust.isPending}
      title={`Do you trust ${project.name}?`}
      description="To work on tasks, Claude Code and the project's own commands run on your computer, with your rights. Say yes only when you know where the code comes from. You are asked once."
      footer={
        <>
          <Button variant="quiet" onClick={onClose} disabled={trust.isPending}>
            Not now
          </Button>
          <Button
            variant="primary"
            disabled={trust.isPending}
            onClick={() => trust.mutateAsync().then(onTrusted, () => {})}
          >
            {more ? "Trust" : "Trust and run"}
          </Button>
        </>
      }
    >
      <WhatRuns projectId={project.id} />
      {trust.isError && <p role="alert">{errorMessage(trust.error)}</p>}
    </Dialog>
  );
}
