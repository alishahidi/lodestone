import * as RD from "@radix-ui/react-dialog";
import { X } from "lucide-react";
import type { ReactNode } from "react";

/** Shared overlay and panel classes for dialogs. */
export const overlayClass = "fixed inset-0 z-40 bg-black/55 backdrop-blur-[2px] animate-fade-in";
export const panelClass =
  "fixed top-1/2 left-1/2 z-50 -translate-x-1/2 -translate-y-1/2 rounded-xl bg-raised p-6 shadow-pop animate-pop-in focus:outline-none";

/** Modal dialog with title, optional description, body and a close button. */
export function Dialog({
  open,
  onOpenChange,
  title,
  description,
  children,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  description?: string;
  children: ReactNode;
}) {
  return (
    <RD.Root open={open} onOpenChange={onOpenChange}>
      <RD.Portal>
        <RD.Overlay className={overlayClass} />
        <RD.Content className={`${panelClass} w-[min(32rem,calc(100vw-2rem))]`}>
          <div className="mb-5 flex items-start justify-between gap-4">
            <div>
              <RD.Title className="text-xl font-bold">{title}</RD.Title>
              {description ? (
                <RD.Description className="mt-1 text-sm text-muted">{description}</RD.Description>
              ) : (
                <RD.Description className="sr-only">{title}</RD.Description>
              )}
            </div>
            <RD.Close
              className="-mt-1 -mr-2 grid size-8 place-items-center rounded-md text-muted transition hover:bg-surface-2 hover:text-fg"
              aria-label="Close"
            >
              <X size={16} aria-hidden />
            </RD.Close>
          </div>
          {children}
        </RD.Content>
      </RD.Portal>
    </RD.Root>
  );
}
