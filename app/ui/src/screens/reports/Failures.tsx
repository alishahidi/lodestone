import { Link } from "react-router";
import type { Failure } from "@/bindings";
import { StatusDot } from "@/components/Status";
import { afterwards, whyFailed } from "./report";

/** Why sessions failed, each with what became of its task. `pathOf` is where the task is shown. */
export function Failures({ failures, pathOf, now }: { failures: Failure[]; pathOf: (f: Failure) => string; now: number }) {
  return (
    <ul>
      {failures.map((f) => (
        <li key={`${f.task_id} ${f.at}`} className="li">
          <StatusDot status="failed" />
          <span className="min-w-0 flex-1 wrap-anywhere">
            <span className="block">
              <Link to={pathOf(f)} className="text-accent hover:underline">
                {f.key}
              </Link>
              : {whyFailed(f)}
            </span>
            <span className="block text-xs text-fg2">{afterwards(f, now)}</span>
          </span>
        </li>
      ))}
    </ul>
  );
}
