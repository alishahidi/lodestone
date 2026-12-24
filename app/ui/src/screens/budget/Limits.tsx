import { useState } from "react";
import type { BudgetRules, LimitRow } from "@/bindings";
import { Button } from "@/components/Button";
import { Icon } from "@/components/Icon";
import { Gauge } from "@/components/Meters";
import { cn } from "@/lib/cn";
import { formatPercent, formatTokens, formatUsed } from "@/lib/format";
import { LimitDialog } from "./LimitDialog";

/** "1.24M of 2.00M", or "1.24M, no limit". */
export function LimitNumbers({ row, className }: { row: LimitRow; className?: string }) {
  return (
    <span className={className}>
      {formatUsed(row.used)}
      <span className="text-fg3">{row.limit ? ` of ${formatTokens(row.limit.limit)}` : ", no limit"}</span>
    </span>
  );
}

/** A limit with its name on the screen. */
export interface NamedLimit {
  row: LimitRow;
  label: string;
  /** What the dialog says about it. */
  about: string;
  /** A few words under its name. */
  note?: string;
}

/** Limits with their gauges. Each can be changed. */
export function LimitList({ limits, rules }: { limits: NamedLimit[]; rules: BudgetRules }) {
  const [editing, setEditing] = useState<NamedLimit | null>(null);
  return (
    <>
      <ul>
        {limits.map((limit) => {
          const { row, label, note } = limit;
          return (
          <li key={`${row.scope}:${row.scope_id ?? ""}`} className="li min-h-12 gap-4! max-[760px]:flex-wrap max-[760px]:gap-y-2!">
            <span className="w-44 shrink-0 max-[1100px]:w-36 max-[760px]:w-20 max-[760px]:min-w-0 max-[760px]:flex-1">
              <span dir="auto" className="block truncate" title={label}>
                {label}
              </span>
              {note && <span className="block text-xs text-fg2">{note}</span>}
            </span>
            <span className={cn("min-w-10 flex-1", row.limit ? "max-[760px]:order-last max-[760px]:basis-full" : "max-[760px]:hidden")}>
              {row.limit && <Gauge value={row.limit.percent} marks={rules} label={`${label}, budget used`} />}
            </span>
            <LimitNumbers row={row} className="w-34 shrink-0 text-right" />
            <span className={cn("w-10 shrink-0 text-right", !row.limit && "text-fg3")}>
              {row.limit && formatPercent(row.limit.percent)}
            </span>
            <Button
              variant="quiet"
              iconOnly
              aria-label={`${row.limit ? "Change" : "Set"} the limit: ${label}`}
              title={row.limit ? "Change the limit" : "Set a limit"}
              onClick={() => setEditing(limit)}
            >
              <Icon name={row.limit ? "edit" : "plus"} />
            </Button>
          </li>
          );
        })}
      </ul>
      {editing && <LimitDialog limit={editing} onClose={() => setEditing(null)} />}
    </>
  );
}
