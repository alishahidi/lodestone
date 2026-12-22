import * as D from "@radix-ui/react-dialog";
import type { ReactNode } from "react";
import { Button } from "./Button";
import { Icon } from "./Icon";

interface Props {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  description?: ReactNode;
  children?: ReactNode;
  /** Buttons, right-aligned. Put the safe choice first. */
  footer?: ReactNode;
}

const scrim = "fixed inset-0 z-40 bg-[color-mix(in_srgb,var(--sunk)_68%,transparent)]";

/** Overlays live inside the frame so they inherit its theme and font. */
function container(): HTMLElement | null {
  return document.querySelector<HTMLElement>(".app");
}

/** A modal dialog: focus is trapped inside and Esc closes it. */
export function Dialog({ open, onOpenChange, title, description, children, footer }: Props) {
  return (
    <D.Root open={open} onOpenChange={onOpenChange}>
      <D.Portal container={container()}>
        <D.Overlay className={scrim} />
        <D.Content className="dlg fixed top-40 left-1/2 z-50 flex w-[480px] max-w-[90vw] -translate-x-1/2 flex-col gap-4 p-6">
          <D.Title className="text-base font-bold">{title}</D.Title>
          <D.Description className={description ? "text-fg2" : "sr-only"}>{description ?? title}</D.Description>
          {children}
          {footer && <div className="flex justify-end gap-2">{footer}</div>}
        </D.Content>
      </D.Portal>
    </D.Root>
  );
}

/** A panel that slides over the right side of the screen, for detail views. */
export function Drawer({ open, onOpenChange, title, description, children, footer }: Props) {
  return (
    <D.Root open={open} onOpenChange={onOpenChange}>
      <D.Portal container={container()}>
        <D.Overlay className={scrim} />
        <D.Content className="drawer fixed! z-50!">
          <div className="flex items-center gap-2 px-6 pt-4">
            <D.Title className="text-xl font-bold">{title}</D.Title>
            <D.Close asChild>
              <Button variant="quiet" iconOnly aria-label="Close" className="ml-auto">
                <Icon name="x" />
              </Button>
            </D.Close>
          </div>
          <D.Description className="sr-only">{description ?? title}</D.Description>
          <div className="scroll flex-1 px-6 py-4">{children}</div>
          {footer && <div className="flex gap-2 border-t border-line px-6 py-2">{footer}</div>}
        </D.Content>
      </D.Portal>
    </D.Root>
  );
}
