import { toast } from "sonner";
import type { LibraryFileState, ProjectLibraryState } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { DataTable, type Column } from "@/components/DataTable";
import { Section } from "@/components/Section";
import { StatusLabel } from "@/components/Status";
import { SureButton } from "@/components/SureButton";
import { errorMessage } from "@/lib/errors";
import { plural } from "@/lib/format";
import { useKeepFocus } from "@/lib/useKeepFocus";
import { useApplyLibrary, usePullFile } from "@/queries/library";
import { FileDiff } from "./FileDiff";
import { handWords, isByHand, syncOf } from "./states";

/** One file that somebody changed, with the three things that can be done about it. */
function ByHand({ project, file }: { project: ProjectLibraryState; file: LibraryFileState }) {
  const pull = usePullFile(project);
  const apply = useApplyLibrary();
  const busy = pull.isPending || apply.isPending;
  const failed = (e: unknown) => void toast.error(errorMessage(e));
  const part = useKeepFocus<HTMLDivElement>();
  // Promises, and no callbacks of `mutate`: this part can be gone before they are called, because the file is fine again.
  const take = (onlyHere: boolean) => {
    if (busy) return;
    void pull.mutateAsync({ path: file.path, onlyHere }).then((item) => {
      toast.success(onlyHere ? `${project.name} has its own ${item.name} now.` : `${item.name} is changed in the library.`);
    }, failed);
  };
  const revert = () => {
    void apply.mutateAsync([{ project, only: [file.path], replace: [file.path] }]).then(([result]) => {
      if (result?.error) return failed(result.error);
      toast.success(`${file.path} is as in the library. A copy is in .lodestone/backups.`);
    }, failed);
  };
  const cannot = Boolean(file.not_pulled);
  return (
    <div ref={part}>
      <Section
        title={`${project.name}: ${handWords(file)}`}
        action={
          <span className="flex flex-wrap items-center justify-end gap-2">
            <Button disabled={cannot} aria-disabled={busy} onClick={() => take(false)}>
              Pull into library
            </Button>
            <Button variant="quiet" disabled={cannot} aria-disabled={busy} onClick={() => take(true)}>
              Keep only here
            </Button>
            {/* Taking the library's text throws somebody's work out of the file. */}
            <SureButton sure="Replace it now" busy={busy} onConfirm={revert}>
              Revert to library
            </SureButton>
          </span>
        }
      >
        {file.not_pulled && <p className="py-3 text-fg2">{file.not_pulled}</p>}
        <FileDiff project={project} file={file} show="by_hand" />
      </Section>
    </div>
  );
}

/** Which projects are not as the library says, and what somebody changed there by hand. */
export function Drift({ projects, applyPath, busy, onCheck }: {
  projects: ProjectLibraryState[];
  /** The way to the changes of one project. */
  applyPath: (projectId: string) => string;
  busy: boolean;
  onCheck: () => void;
}) {
  const changed = (p: ProjectLibraryState) => p.files.filter((f) => f.changes);
  const columns: Column<ProjectLibraryState>[] = [
    { key: "project", header: "Project", width: "16%", cell: (p) => <b dir="auto" className="block truncate" title={p.name}>{p.name}</b> },
    {
      key: "state",
      header: "State",
      width: "20%",
      cell: (p) => {
        const { status, word } = syncOf(p);
        return <StatusLabel status={status}>{word}</StatusLabel>;
      },
    },
    {
      key: "hand",
      header: "Changed by hand",
      width: "34%",
      cell: (p) => {
        const [first, ...more] = [...p.files.filter(isByHand).map(handWords), ...p.files.filter((f) => f.state === "refused").map((f) => `${f.path} cannot be used`)];
        const text = p.error ?? (first ? `${first}${more.length > 0 ? `, and ${more.length} more` : ""}` : "nothing");
        return (
          <span className={first || p.error ? "block truncate" : "text-fg3"} title={text}>
            {text}
          </span>
        );
      },
    },
    {
      key: "library",
      header: "Library changed",
      width: "16%",
      align: "right",
      cell: (p) => (changed(p).length > 0 ? plural(changed(p).length, "file") : "none"),
    },
    {
      key: "open",
      header: "",
      width: "14%",
      align: "right",
      cell: (p) =>
        ["in sync", "nothing to apply", "cannot be read"].includes(syncOf(p).word) ? null : (
          <LinkButton to={applyPath(p.project_id)} aria-label={`${p.applied ? "Compare" : "Apply to"} ${p.name}`}>
            {p.applied ? "Compare" : "Apply"}
          </LinkButton>
        ),
    },
  ];
  const byHand = projects.flatMap((project) => project.files.filter(isByHand).map((file) => ({ project, file })));
  return (
    <div className="flex min-w-0 flex-col gap-6">
      <div className="flex min-w-0 flex-wrap items-center gap-x-4 gap-y-2">
        <p className="min-w-0 flex-1 text-fg2">The files in your projects beside what the library says now.</p>
        <Button aria-disabled={busy} onClick={() => !busy && onCheck()}>
          {busy ? "Checking" : "Check now"}
        </Button>
      </div>
      <div className="min-w-0 overflow-x-auto">
        <div className="min-w-[720px]">
          <DataTable columns={columns} rows={projects} rowKey={(p) => p.project_id} label="Projects beside the library" />
        </div>
      </div>
      {byHand.map(({ project, file }) => (
        <ByHand key={`${project.project_id} ${file.path}`} project={project} file={file} />
      ))}
    </div>
  );
}
