import type { FoundLink, ProjectLink } from "@/bindings";
import { DecideButton } from "@/components/Button";
import { useDecideFound } from "@/queries/links";
import { FOUND_LIST } from "./useKeptFocus";

/** The links that were found, each with what speaks for it. Nothing is a link before the user keeps it. */
export function FoundLinks({ found, onKept }: { found: FoundLink[]; onKept: (link: ProjectLink) => void }) {
  const decide = useDecideFound();
  if (found.length === 0) return null;
  // The list can be gone before the answer is here, so the answer is not left to a callback of `mutate`.
  const keep = (one: FoundLink) => void decide.mutateAsync({ found: one, keep: true }).then((link) => link && onKept(link), () => undefined);
  return (
    <ul id={FOUND_LIST} aria-label="Links that were found" className="flex min-w-0 flex-col gap-2">
      {found.map((one) => (
        <li key={one.id} className="band">
          <span className="min-w-0 flex-[1_1_240px] wrap-anywhere">
            Found: {one.why}
          </span>
          <span className="flex gap-2">
            <DecideButton busy={decide.isPending} aria-label={`Keep link: ${one.why}`} onDecide={() => keep(one)}>
              Keep link
            </DecideButton>
            <DecideButton variant="quiet" busy={decide.isPending} aria-label={`Dismiss: ${one.why}`} onDecide={() => decide.mutate({ found: one, keep: false })}>
              Dismiss
            </DecideButton>
          </span>
        </li>
      ))}
    </ul>
  );
}
