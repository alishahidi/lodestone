import type { GitNow, Project } from "@/bindings";
import { Select } from "@/components/Select";
import { branchOptions } from "@/lib/branches";
import { errorMessage } from "@/lib/errors";
import { useShared, useTarget } from "@/queries/git";

/** The branch into which the one that is checked out goes when it is finished. The user can choose another one. */
export function TargetSelect({ project, now }: { project: Project; now: GitNow }) {
  const choose = useTarget(project.id);
  const shared = useShared(project.id);
  const { branch, target } = now;
  if (!branch) return null;
  return (
    <>
      <Select
        className="w-auto! max-w-60"
        aria-label={`Target of ${branch}`}
        title={target ? `From: ${target.why}` : undefined}
        placeholder="Choose a branch"
        find="Find a branch"
        value={target?.value ?? ""}
        busy={choose.isPending}
        options={branchOptions([...(target ? [target.value] : []), ...now.targets], { shared })}
        onChange={(to) => choose.mutate({ name: branch, target: to })}
      />
      {choose.isError && (
        <span role="alert" className="min-w-0 text-failed wrap-anywhere">
          {errorMessage(choose.error)}
        </span>
      )}
    </>
  );
}
