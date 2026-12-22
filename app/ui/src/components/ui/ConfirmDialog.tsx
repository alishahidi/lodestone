import * as AD from "@radix-ui/react-alert-dialog";
import { AlertTriangle } from "lucide-react";
import { Button } from "./Button";
import { overlayClass, panelClass } from "./Dialog";

/** Confirmation for destructive actions. The safe choice has focus by default. */
export function ConfirmDialog({
  open,
  onOpenChange,
  title,
  description,
  confirmLabel,
  onConfirm,
  busy = false,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  description: string;
  confirmLabel: string;
  onConfirm: () => void;
  busy?: boolean;
}) {
  return (
    <AD.Root open={open} onOpenChange={onOpenChange}>
      <AD.Portal>
        <AD.Overlay className={overlayClass} />
        <AD.Content className={`${panelClass} w-[min(28rem,calc(100vw-2rem))]`}>
          <div className="flex gap-4">
            <div className="grid size-9 shrink-0 place-items-center rounded-full bg-st-failed/12 text-st-failed ring-1 ring-st-failed/30">
              <AlertTriangle size={16} aria-hidden />
            </div>
            <div className="min-w-0">
              <AD.Title className="text-base font-bold">{title}</AD.Title>
              <AD.Description className="mt-1.5 text-sm text-muted">{description}</AD.Description>
            </div>
          </div>
          <div className="mt-6 flex justify-end gap-2">
            <AD.Cancel asChild>
              <Button>Cancel</Button>
            </AD.Cancel>
            <Button variant="danger" onClick={onConfirm} disabled={busy}>
              {busy ? "Working…" : confirmLabel}
            </Button>
          </div>
        </AD.Content>
      </AD.Portal>
    </AD.Root>
  );
}
