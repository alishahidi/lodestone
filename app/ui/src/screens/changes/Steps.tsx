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
  actions?: ReactNode;
  children: ReactNode;
}

/** The page of one change set: its title and how far it is, and below them the open step. */
export function Steps({ at, shown, actions, children }: Props) {
  return (
    <div className="place">
    <div className="placehead flex-wrap gap-x-6!">
      <h1 className="font-bold">Several projects at once</h1>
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
      {actions && <div className="ml-auto flex items-center gap-2">{actions}</div>}
    </div>
    <div className="scroll relative flex min-w-0 flex-1 flex-col gap-6 p-4">{children}</div>
    </div>
  );
}
