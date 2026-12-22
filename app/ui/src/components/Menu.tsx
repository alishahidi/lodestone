import * as M from "@radix-ui/react-dropdown-menu";
import type { ReactNode } from "react";
import { cn } from "@/lib/cn";
import { Icon, type IconName } from "./Icon";

/** One entry in a {@link Menu}. */
export interface MenuItem {
  label: string;
  icon?: IconName;
  danger?: boolean;
  /** Marks the current choice, for example the open workspace. */
  current?: boolean;
  onSelect: () => void;
}

/** A dropdown menu opened by `trigger`; arrow keys move, Enter picks. */
export function Menu({
  trigger,
  items,
  label,
  align = "end",
  className,
}: {
  trigger: ReactNode;
  items: MenuItem[];
  label: string;
  align?: "start" | "end";
  className?: string;
}) {
  return (
    <M.Root>
      <M.Trigger asChild>{trigger}</M.Trigger>
      <M.Portal container={document.querySelector<HTMLElement>(".app")}>
        <M.Content
          align={align}
          sideOffset={4}
          collisionPadding={8}
          aria-label={label}
          className={cn("dlg scroll z-50 max-h-(--radix-dropdown-menu-content-available-height) max-w-[min(360px,90vw)] min-w-[200px] p-1", className)}
        >
          {items.map((i) => (
            <M.Item
              key={i.label}
              onSelect={i.onSelect}
              className={cn(
                "nav outline-none data-[highlighted]:bg-raise data-[highlighted]:text-fg",
                i.danger && "text-failed!",
                i.current && "font-bold text-fg",
              )}
            >
              {i.icon && <Icon name={i.icon} />}
              <span className="min-w-0 flex-1 truncate">{i.label}</span>
              {i.current && <Icon name="check" label="current" />}
            </M.Item>
          ))}
        </M.Content>
      </M.Portal>
    </M.Root>
  );
}
