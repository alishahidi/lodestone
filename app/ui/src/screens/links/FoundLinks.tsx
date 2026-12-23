import { useEffect, useRef, type MouseEvent } from "react";
import type { FoundLink, ProjectLink } from "@/bindings";
import { Button } from "@/components/Button";
import { useDecideFound } from "@/queries/links";

/** The links that were found, each with what speaks for it. Nothing is a link before the user keeps it. */
export function FoundLinks({ found, onKept }: { found: FoundLink[]; onKept: (link: ProjectLink) => void }) {
  const decide = useDecideFound();
  const list = useRef<HTMLUListElement>(null);
  const wasDecided = useRef(false);
  useEffect(() => {
    // The button that was clicked is gone with its line, and the keyboard goes on with the next one.
    if (!wasDecided.current) return;
    wasDecided.current = false;
    if (document.activeElement !== document.body) return;
    (list.current?.querySelector("button") ?? document.getElementById("main"))?.focus();
  }, [found]);
  if (found.length === 0) return null;
  const press = (one: FoundLink, keep: boolean) => (e: MouseEvent) => {
    // The second half of a double click would decide about the next one, which moved to the same place.
    if (decide.isPending || e.detail > 1) return;
    wasDecided.current = true;
    decide.mutate({ found: one, keep }, { onSuccess: (link) => link && onKept(link) });
  };
  return (
    <ul ref={list} aria-label="Links that were found" className="flex min-w-0 flex-col gap-2">
      {found.map((one) => (
        <li key={one.id} className="band">
          <span className="min-w-0 flex-[1_1_240px] wrap-anywhere">
            Found: {one.why}
          </span>
          <span className="flex gap-2">
            <Button
              aria-disabled={decide.isPending}
              aria-label={`Keep link: ${one.why}`}
              onKeyDown={(e) => e.repeat && e.preventDefault()}
              onClick={press(one, true)}
            >
              Keep link
            </Button>
            <Button
              variant="quiet"
              aria-disabled={decide.isPending}
              aria-label={`Dismiss: ${one.why}`}
              onKeyDown={(e) => e.repeat && e.preventDefault()}
              onClick={press(one, false)}
            >
              Dismiss
            </Button>
          </span>
        </li>
      ))}
    </ul>
  );
}
