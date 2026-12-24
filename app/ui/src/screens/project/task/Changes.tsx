import { useMemo, useState } from "react";
import type { Task } from "@/bindings";
import { DiffView } from "@/components/DiffView";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { filesOf, type FilePatch } from "@/lib/patch";
import { isActive } from "@/lib/tasks";
import { useTaskDiff } from "@/queries/hooks";

/** Lines of a file that are shown without asking. */
const SHORT = 400;

/** One file of a patch, folded when it is long. */
export function FileChange({ file }: { file: FilePatch }) {
  const [open, setOpen] = useState(file.lines.length <= SHORT);
  return (
    <section aria-label={file.path}>
      <div className="hd">
        <h3 dir="auto" className="min-w-0 truncate" title={file.path}>
          {file.path}
        </h3>
        <span className="shrink-0 text-fg2">
          +{file.added} -{file.removed}
        </span>
        {file.lines.length > SHORT && (
          <button type="button" className="lk ml-auto" aria-expanded={open} onClick={() => setOpen(!open)}>
            {open ? "Hide" : `Show ${file.lines.length} lines`}
          </button>
        )}
      </div>
      {open && <DiffView lines={file.lines} label={`Diff of ${file.path}`} />}
    </section>
  );
}

/** Everything the task changed so far, or its commit. */
export function Changes({ task }: { task: Task }) {
  const live = isActive(task);
  const diff = useTaskDiff(task.id, live);
  const files = useMemo(() => filesOf(diff.data?.patch ?? ""), [diff.data]);
  if (diff.isError && diff.data === undefined) return <ErrorState title="Could not read the change" error={diff.error} onRetry={() => diff.refetch()} />;
  if (diff.data === undefined) return <LoadingState label="Loading the change" rows={6} />;
  if (files.length === 0) return <p className="text-fg2">{live ? "Nothing is changed yet." : "This task has no change."}</p>;
  return (
    <div className="flex min-w-0 flex-col gap-4">
      {files.map((file) => (
        <FileChange key={file.path} file={file} />
      ))}
      {diff.data?.cut && <p className="text-fg2">The rest is too long to show here. Look at it with git.</p>}
    </div>
  );
}
