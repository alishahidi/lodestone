import * as T from "@radix-ui/react-tabs";
import type { ReactNode } from "react";
import { cn } from "@/lib/cn";

/** One tab and its panel. */
export interface TabItem {
  value: string;
  label: ReactNode;
  content: ReactNode;
  disabled?: boolean;
}

/** Tabs on a hairline; arrow keys move between them. Pass `value` to drive them from the route. */
export function Tabs({
  items,
  value,
  onValueChange,
  label,
  action,
  title,
}: {
  items: TabItem[];
  value?: string;
  onValueChange?: (value: string) => void;
  label: string;
  /** Controls for the open tab, at the right end of the row. */
  action?: ReactNode;
  /** For a page that fills the window: its name stands before the tabs, and each panel scrolls by itself. */
  title?: string;
}) {
  return (
    <T.Root defaultValue={value ? undefined : items[0]?.value} value={value} onValueChange={onValueChange} className={title ? "place" : undefined}>
      <div className={title ? "placehead py-0!" : "flex flex-wrap items-center gap-x-4 border-b border-line"}>
        {title && <h1 className="shrink-0 font-bold">{title}</h1>}
        <T.List aria-label={label} className={cn("tabs max-w-full border-b-0", title && "min-w-0 flex-initial!")}>
          {items.map((i) => (
            <T.Trigger
              key={i.value}
              value={i.value}
              disabled={i.disabled}
              className="tab disabled:cursor-not-allowed disabled:opacity-55 data-[state=active]:border-b-accent data-[state=active]:font-bold data-[state=active]:text-fg"
            >
              {i.label}
            </T.Trigger>
          ))}
        </T.List>
        {action && <div className="ml-auto py-1">{action}</div>}
      </div>
      {items.map((i) => (
        <T.Content key={i.value} value={i.value} className={title ? "appear flex min-h-0 flex-1 flex-col data-[state=inactive]:hidden" : action === undefined ? "appear pt-6" : "appear pt-4"}>
          {i.content}
        </T.Content>
      ))}
    </T.Root>
  );
}
