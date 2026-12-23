import type { ReactNode } from "react";
import { Link } from "react-router";
import { StatusLabel } from "@/components/Status";

/** The steps after the approval. The user goes back and forth between them. */
export type ShownStep = "plan" | "live" | "review";
const steps: { word: string; to?: ShownStep }[] = [{ word: "Describe" }, { word: "Plan", to: "plan" }, { word: "Live", to: "live" }, { word: "Review", to: "review" }];

interface Props {
  /** How far the change set is. Counts from 0; after the last step all are done. */
  at: number;
  /** The step on the screen, when the user can open others. */
  shown?: ShownStep;
  children?: ReactNode;
}

/** The title of the screen and how far the change set is. */
export function Steps({ at, shown, children }: Props) {
  return (
    <div className="flex min-h-8 min-w-0 shrink-0 flex-wrap items-center gap-x-6 gap-y-2">
      <h1 className="text-xl font-bold">Workspace task</h1>
      <ol className="flex min-w-0 flex-wrap items-center gap-x-6 gap-y-1" aria-label="Progress">
        {steps.map(({ word, to }, i) => {
          const isCurrent = shown ? to === shown : i === at;
          const label = (
            <StatusLabel status={i < at ? "done" : i === at ? "in_progress" : "todo"}>
              <span className={isCurrent ? "font-bold" : "text-fg2"}>{word}</span>
            </StatusLabel>
          );
          return (
            <li key={word} aria-current={isCurrent ? "step" : undefined}>
              {shown && to && !isCurrent ? (
                <Link className="hover:underline" to={{ search: `?step=${to}` }} replace>
                  {label}
                </Link>
              ) : (
                label
              )}
            </li>
          );
        })}
      </ol>
      {children && <div className="ml-auto flex items-center gap-2">{children}</div>}
    </div>
  );
}
