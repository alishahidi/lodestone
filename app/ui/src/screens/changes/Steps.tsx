import type { ReactNode } from "react";
import { StatusLabel } from "@/components/Status";

const steps = ["Describe", "Plan"];

/** The title of the screen and how far the change set is. `at` counts from 0; after the last step all are done. */
export function Steps({ at, children }: { at: number; children?: ReactNode }) {
  return (
    <div className="flex min-h-8 min-w-0 flex-wrap items-center gap-x-6 gap-y-2">
      <h1 className="text-xl font-bold">Workspace task</h1>
      <ol className="flex min-w-0 items-center gap-6" aria-label="Progress">
        {steps.map((step, i) => (
          <li key={step} aria-current={i === at ? "step" : undefined}>
            <StatusLabel status={i < at ? "done" : i === at ? "in_progress" : "todo"}>
              <span className={i === at ? "font-bold" : "text-fg2"}>{step}</span>
            </StatusLabel>
          </li>
        ))}
      </ol>
      {children && <div className="ml-auto flex items-center gap-2">{children}</div>}
    </div>
  );
}
