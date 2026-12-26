import * as M from "@radix-ui/react-dropdown-menu";
import { useRef, useState, type ReactNode } from "react";
import { cn } from "@/lib/cn";
import { Button } from "./Button";
import { Icon, type IconName } from "./Icon";
import { Leaves } from "./Moves";

/** One entry in a {@link Menu}. */
export interface MenuItem {
  label: string;
  /** What it does, in a line below. */
  note?: string;
  icon?: IconName;
  danger?: boolean;
  /** Marks the current choice, for example the open workspace. */
  current?: boolean;
  /** Why it cannot be chosen now. It takes the place of the note. */
  why?: string | null;
  onSelect: () => void;
}

/** The entries of a menu. What was chosen is given to `onClosed`, so that it begins when the keyboard is back where it was. */
export function MenuList({ items, label, align = "end", className, onClosed }: {
  items: MenuItem[];
  label: string;
  align?: "start" | "end";
  className?: string;
  onClosed: (e: Event, run: (() => void) | undefined) => void;
}) {
  const list = useRef<HTMLDivElement>(null);
  const chosen = useRef<() => void>(undefined);
  return (
    <M.Portal container={document.querySelector<HTMLElement>(".app")}>
      <M.Content
        ref={list}
        align={align}
        sideOffset={4}
        collisionPadding={8}
        aria-label={label}
        onCloseAutoFocus={(e) => {
          const run = chosen.current;
          chosen.current = undefined;
          onClosed(e, run);
        }}
        className={cn("dlg scroll z-50 max-h-(--radix-dropdown-menu-content-available-height) max-w-[min(360px,90vw)] min-w-[200px] p-1", className)}
      >
        <Leaves of={list} />
        {items.map((i) => {
          const note = i.why ?? i.note;
          return (
            <M.Item
              key={i.label}
              // Not `disabled`: then the keyboard would go past it, and nobody would hear why.
              aria-disabled={i.why ? true : undefined}
              onSelect={(e) => (i.why ? e.preventDefault() : (chosen.current = i.onSelect))}
              className={cn(
                "nav h-auto! min-h-8 py-1.5 outline-none data-[highlighted]:bg-sel data-[highlighted]:text-fg",
                i.danger && "text-failed!",
                i.current && "font-bold text-fg",
                i.why && "cursor-not-allowed",
              )}
            >
              {i.icon && <Icon name={i.icon} className={cn(note && "self-start mt-0.5", i.why && "opacity-55")} />}
              <span className="min-w-0 flex-1">
                <span className={cn("block truncate", note && "text-fg", i.why && "opacity-55")}>{i.label}</span>
                {note && <span className="block text-xs whitespace-normal text-fg2">{note}</span>}
              </span>
              {i.current && <Icon name="check" label="current" />}
            </M.Item>
          );
        })}
      </M.Content>
    </M.Portal>
  );
}

/** A dropdown menu opened by `trigger`; arrow keys move, Enter picks. */
export function Menu({
  trigger,
  items,
  label,
  align = "end",
  blocked = false,
  className,
}: {
  trigger: ReactNode;
  items: MenuItem[];
  label: string;
  align?: "start" | "end";
  /** It does not open now. */
  blocked?: boolean;
  className?: string;
}) {
  const button = useRef<HTMLButtonElement>(null);
  const [isOpen, setOpen] = useState(false);
  return (
    <M.Root open={isOpen} onOpenChange={(to) => setOpen(to && !blocked)}>
      <M.Trigger ref={button} asChild>{trigger}</M.Trigger>
      <MenuList
        label={label}
        items={items}
        align={align}
        className={className}
        // With the keyboard on the button, a dialog that opens now can give it back too.
        onClosed={(e, run) => {
          if (!run) return;
          e.preventDefault();
          button.current?.focus();
          run();
        }}
      />
    </M.Root>
  );
}

/** What is needed seldom, behind three dots. `of` says for a screen reader what it is about. Nothing without entries. */
export function More({ of, items, busy = false, waits = false }: {
  of: string;
  items: MenuItem[];
  /** What was chosen here goes on. */
  busy?: boolean;
  /** It came a moment ago, so a click may not be meant for it. */
  waits?: boolean;
}) {
  if (items.length === 0) return null;
  return (
    <Menu
      label={`More for ${of}`}
      items={items}
      blocked={busy || waits}
      trigger={
        <Button iconOnly busy={busy} waits={waits} aria-label={`More for ${of}`} title="More">
          <Icon name="more" />
        </Button>
      }
    />
  );
}
