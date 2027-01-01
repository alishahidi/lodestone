import * as D from "@radix-ui/react-dialog";
import { useRef, type ReactNode } from "react";
import { Button } from "./Button";
import { Icon } from "./Icon";
import { Leaves } from "./Moves";

interface Props {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  description?: ReactNode;
  children?: ReactNode;
  /** Buttons, right-aligned. Put the safe choice first. */
  footer?: ReactNode;
  /** A change is being saved: the dialog stays until it is done, so its result is not lost. */
  busy?: boolean;
  /** The first control changes something, so the dialog itself gets the keyboard: a second Enter must do nothing. */
  careful?: boolean;
}

/** What covers the screen behind a dialog. */
export const scrim = "scrimmed fixed inset-0 z-40 bg-[color-mix(in_srgb,var(--sunk)_68%,transparent)]";

/** Overlays live inside the frame so they inherit its theme and font. */
function container(): HTMLElement | null {
  return document.querySelector<HTMLElement>(".app");
}

/** The dialog that is open now, the one on top when there are more. The screen behind it does not take the keyboard. */
const topDialog = () => [...document.querySelectorAll<HTMLElement>('[role="dialog"][data-state="open"]')].at(-1);

/**
 * Gives focus back to whatever had it before the dialog opened. If that is gone, for example because it was deleted,
 * and nothing else took the focus, it goes to the dialog below, to the part that stands open beside the page, or to the start of the screen. Esc closes only the dialog on top.
 */
export function useKeyboard(careful = false) {
  const opener = useRef<HTMLElement | null>(null);
  /** The part that it was opened from, for when the button is gone. */
  const around = useRef<HTMLElement | null>(null);
  const content = useRef<HTMLDivElement>(null);
  return {
    ref: content,
    // For a moment after another dialog opens over this one, both hear the key.
    onEscapeKeyDown: (e: Event) => {
      // An open list closes first, and hears the key itself.
      if (topDialog() !== content.current || content.current?.querySelector(".pop:not([data-picture])")) e.preventDefault();
    },
    onOpenAutoFocus: (e: Event) => {
      const now = document.activeElement;
      // On the page itself there is no focus, for example when the link that opened this went with its screen.
      if (now instanceof HTMLElement && now !== document.body) {
        opener.current ??= now;
        around.current ??= now.closest<HTMLElement>('[role="dialog"]');
      }
      if (!careful || !(e.currentTarget instanceof HTMLElement)) return;
      e.preventDefault();
      e.currentTarget.focus();
    },
    onCloseAutoFocus: (e: Event) => {
      e.preventDefault();
      // Strict mode closes and reopens a dialog that is still on the screen.
      if (e.target instanceof Node && e.target.isConnected) return;
      // Another one can be open by now, for example the search. It keeps the keyboard, unless this one was opened from inside it.
      const top = topDialog();
      if (top?.contains(document.activeElement) && !top.contains(opener.current)) {
        opener.current = null;
        return;
      }
      // The screen may have given it a better place already.
      const lost = document.activeElement === document.body;
      const target = opener.current?.isConnected ? opener.current : lost && ((around.current?.isConnected ? around.current : top) ?? document.querySelector<HTMLElement>('#main [role="dialog"]') ?? document.getElementById("main"));
      if (target) target.focus();
      opener.current = null;
      around.current = null;
    },
  };
}

/** A modal dialog: focus is trapped inside and Esc closes it. */
export function Dialog({ open, onOpenChange, title, description, children, footer, busy, careful }: Props) {
  const keyboard = useKeyboard(careful);
  return (
    <D.Root open={open} onOpenChange={(next) => !busy && onOpenChange(next)}>
      <D.Portal container={container()}>
        <D.Overlay className={scrim} />
        <D.Content
          {...keyboard}
          className="dlg scroll fixed top-(--top) inset-x-0 z-50 mx-auto flex max-h-[calc(100vh-var(--top)-16px)] w-[480px] max-w-[90vw] scroll-pb-20 flex-col gap-4 p-6 wrap-anywhere [--top:min(160px,20vh)]"
        >
          <Leaves of={keyboard.ref} />
          <D.Title className="text-base font-bold">{title}</D.Title>
          <D.Description className={description ? "text-fg2" : "sr-only"}>{description ?? title}</D.Description>
          {children}
          {/* Why a button is off stands at the start, so that the main button is always the last. */}
          {/* A long dialog scrolls below them. */}
          {footer && <div className="sticky -bottom-6 z-1 -mx-6 -mb-6 flex flex-wrap items-center justify-end gap-2 bg-over px-6 pt-3 pb-6 *:data-why:order-first *:data-why:mr-auto *:data-why:basis-40 *:data-why:grow">{footer}</div>}
        </D.Content>
      </D.Portal>
    </D.Root>
  );
}

interface DrawerProps extends Props {
  /** A line above the title. */
  above?: ReactNode;
}

/** A panel that slides over the right side of the screen, for detail views. */
export function Drawer({ open, onOpenChange, title, description, children, footer, busy, above }: DrawerProps) {
  const keyboard = useKeyboard();
  return (
    <D.Root open={open} onOpenChange={(next) => !busy && onOpenChange(next)}>
      <D.Portal container={container()}>
        <D.Overlay className={scrim} />
        <D.Content {...keyboard} className="drawer fixed! z-50!">
          <Leaves of={keyboard.ref} />
          <div className="flex min-w-0 items-center gap-2 px-6 pt-4">
            {above ?? <D.Title className="min-w-0 text-xl font-bold [overflow-wrap:anywhere]"><bdi>{title}</bdi></D.Title>}
            <D.Close asChild>
              <Button variant="quiet" iconOnly aria-label="Close" className="ml-auto shrink-0">
                <Icon name="x" />
              </Button>
            </D.Close>
          </div>
          {above !== undefined && (
            <D.Title className="px-6 pt-2 text-xl font-bold [overflow-wrap:anywhere]">{title}</D.Title>
          )}
          <D.Description className="sr-only">{description ?? title}</D.Description>
          <div className="scroll mt-3 flex-1 border-t border-line px-6 py-4">{children}</div>
          {footer && <div className="flex flex-wrap gap-2 border-t border-line px-6 py-2">{footer}</div>}
        </D.Content>
      </D.Portal>
    </D.Root>
  );
}
