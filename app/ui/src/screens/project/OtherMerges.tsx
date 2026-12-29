import type { Project, Understood } from "@/bindings";
import { Button } from "@/components/Button";
import { Select } from "@/components/Select";
import { useBranchIdeas } from "@/queries/branches";
import { useProjects } from "@/queries/hooks";
import { useBranches } from "@/stores/branches";
import { useTrustFirst } from "./plan/useTrustFirst";

/** The same merge in another project, as the request asks for it. */
export interface OtherMerge {
  project: Project;
  from: string;
  /** The branch that gets it. Unknown until the user chooses, when no branch there has the same name. */
  into: string | undefined;
  options: string[];
}

/** The names of projects that get the same merge. Nothing else is changed in another project from here. */
export function mergedToo({ steps, projects = [] }: Understood): { from: string; names: string[] } | null {
  const from = steps.find((s) => s.step === "get")?.branch;
  const names = projects.filter((p) => p.changes).map((p) => p.name);
  return from && names.length > 0 ? { from, names } : null;
}

/** The merges in other projects. `chosen` is what the user chose there, by the name of the project. */
export function useOtherMerges(project: Project, answer: Understood | undefined, chosen: Record<string, string>): OtherMerge[] {
  const all = answer && mergedToo(answer);
  const known = useProjects(project.workspace_id).data ?? [];
  const others = all ? known.map((p) => p.project).filter((p) => all.names.includes(p.name)) : [];
  const [own, ...ideas] = useBranchIdeas(all ? [project.id, ...others.map((p) => p.id)] : [], "");
  const picked = useBranches((s) => s.chosen[project.id]);
  const target = answer?.branch ?? picked?.name ?? own?.data?.choice.name;
  return others.map((other, i) => {
    const options = (ideas[i]?.data?.options ?? []).map((o) => o.name).filter((name) => name !== all?.from);
    return { project: other, from: all?.from ?? "", options, into: chosen[other.name] ?? options.find((name) => name === target) };
  });
}

export const isReady = ({ project, into }: OtherMerge) => Boolean(project.trusted_at) && into !== undefined;

/** One project that gets the merge too: which branch of it, and whether it may run something there. */
export function OtherMergeRow({ merge: { project, from, into, options }, onInto, onWithout }: { merge: OtherMerge; onInto: (branch: string) => void; onWithout: () => void }) {
  const { withTrust, dialog } = useTrustFirst(project);
  return (
    <li className="flex min-w-0 flex-wrap items-center gap-2">
      <span className="min-w-0 wrap-anywhere">
        <b>{project.name}</b>: <bdi>{from}</bdi> into
      </span>
      <Select
        aria-label={`Branch of ${project.name}`}
        className="w-auto! max-w-72"
        find="Find a branch"
        value={into ?? ""}
        options={[...(into ? [] : [{ value: "", label: "Choose the branch" }]), ...options.map((name) => ({ value: name, label: name }))]}
        onChange={(name) => name && onInto(name)}
      />
      {!project.trusted_at && <Button onClick={() => withTrust(() => undefined)}>{`Trust ${project.name}`}</Button>}
      <Button variant="quiet" aria-label={`Leave out ${project.name}`} onClick={onWithout}>Leave out</Button>
      {dialog}
    </li>
  );
}
