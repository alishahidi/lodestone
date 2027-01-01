import type { WalkEnds } from "@/bindings";
import { Icon } from "@/components/Icon";
import { LinkButton } from "@/components/Button";
import { errorMessage } from "@/lib/errors";
import { plural } from "@/lib/format";
import { useGitNow } from "@/queries/git";

/** Files that are not committed stop a merge into the branch that is checked out. That is said before the work, and not after it. */
function NotCommitted({ projectId, into }: { projectId: string; into: string }) {
  const now = useGitNow(projectId).data;
  if (!now || now.branch !== into || now.changed === 0) return null;
  return (
    <p className="flex min-w-0 flex-wrap items-center gap-2 pt-2 text-human">
      <span className="min-w-0 wrap-anywhere">{`${plural(now.changed, "file")} in ${into} ${now.changed === 1 ? "is" : "are"} not committed. Commit first: a commit after the start means that the tests run twice.`}</span>
      <LinkButton to={`/p/${projectId}/code`}>Look at them and commit</LinkButton>
    </p>
  );
}

/** Which branch goes into which one, in one line. Lodestone says it, and not Claude Code: a merge does exactly this. */
export function MergeLine({ projectId, ends, error }: { projectId: string; ends: WalkEnds | null; error?: unknown }) {
  if (error) return <p role="alert" className="pt-2 text-human wrap-anywhere">{errorMessage(error)}</p>;
  if (!ends) return <p className="pt-2 text-fg2">Looking at the branches</p>;
  return (
    <>
    <p aria-label="The merge" className="flex min-w-0 flex-wrap items-center gap-x-2 pt-2 font-bold">
      <Icon name="git" />
      <bdi dir="ltr" className="wrap-anywhere">{ends.from}</bdi>
      <span aria-hidden="true">→</span>
      <span className="sr-only">goes into</span>
      <bdi dir="ltr" className="wrap-anywhere">{ends.into}</bdi>
      {ends.is_new && <span className="text-xs font-normal text-fg2">new, made when it starts</span>}
    </p>
    {!ends.is_new && <NotCommitted projectId={projectId} into={ends.into} />}
    </>
  );
}
