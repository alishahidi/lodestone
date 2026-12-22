import * as T from "@radix-ui/react-tabs";
import type { ReactNode } from "react";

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
}: {
  items: TabItem[];
  value?: string;
  onValueChange?: (value: string) => void;
  label: string;
}) {
  return (
    <T.Root defaultValue={value ? undefined : items[0]?.value} value={value} onValueChange={onValueChange}>
      <T.List aria-label={label} className="tabs">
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
      {items.map((i) => (
        <T.Content key={i.value} value={i.value} className="pt-4">
          {i.content}
        </T.Content>
      ))}
    </T.Root>
  );
}
