import type { WalkEnds } from "@/bindings";
import { Icon } from "@/components/Icon";
import { errorMessage } from "@/lib/errors";

/** Which branch goes into which one, in one line. Lodestone says it, and not Claude Code: a merge does exactly this. */
export function MergeLine({ ends, error }: { ends: WalkEnds | null; error?: unknown }) {
  if (error) return <p role="alert" className="pt-2 text-human wrap-anywhere">{errorMessage(error)}</p>;
  if (!ends) return <p className="pt-2 text-fg2">Looking at the branches</p>;
  return (
    <p aria-label="The merge" className="flex min-w-0 flex-wrap items-center gap-x-2 pt-2 font-bold">
      <Icon name="git" />
      <bdi dir="ltr" className="wrap-anywhere">{ends.from}</bdi>
      <span aria-hidden="true">→</span>
      <span className="sr-only">goes into</span>
      <bdi dir="ltr" className="wrap-anywhere">{ends.into}</bdi>
      {ends.is_new && <span className="text-xs font-normal text-fg2">new, made when it starts</span>}
    </p>
  );
}
