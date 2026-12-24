import { forwardRef, useEffect, useId, useState, type ButtonHTMLAttributes, type MouseEvent } from "react";
import { Link, type LinkProps } from "react-router";
import { cn } from "@/lib/cn";
import { useLate } from "@/lib/useLate";

/** How a button looks. `quiet` has a soft ground and no border; the danger variants are for destructive actions. */
export type ButtonVariant = "default" | "primary" | "quiet" | "danger" | "quietDanger";

// While it works, its padding makes room for the spinner, or the spinner takes the place of its icon: the width stays.
const base =
  "inline-flex h-8 shrink-0 cursor-pointer items-center justify-center gap-2 whitespace-nowrap rounded border px-3 transition-[color,background-color,border-color,opacity,translate] duration-(--quick) ease-(--ease) disabled:cursor-not-allowed disabled:opacity-55 aria-disabled:cursor-not-allowed aria-disabled:opacity-55 data-calm:cursor-default data-calm:opacity-100 not-disabled:not-aria-disabled:active:translate-y-px aria-busy:[&>svg]:hidden aria-busy:not-has-[>svg]:gap-1 aria-busy:not-has-[>svg]:px-[5px]";
const on = "not-disabled:not-aria-disabled";
const variants: Record<ButtonVariant, string> = {
  default: `border-line2 text-fg ${on}:hover:border-fg3 ${on}:hover:bg-raise ${on}:active:bg-over data-[state=open]:border-fg3 data-[state=open]:bg-raise`,
  primary: `border-fill bg-fill font-bold text-onfill ${on}:hover:border-transparent ${on}:hover:bg-(--fill-over) ${on}:active:bg-(--fill-down) data-[state=open]:bg-(--fill-over)`,
  quiet: `border-transparent bg-(--soft) text-fg2 ${on}:hover:bg-(--soft-over) ${on}:hover:text-fg ${on}:active:bg-(--soft-down) data-[state=open]:bg-(--soft-over) data-[state=open]:text-fg`,
  danger: `border-line2 text-failed ${on}:hover:border-failed ${on}:hover:bg-raise ${on}:active:bg-over`,
  quietDanger: `border-transparent bg-(--soft) text-failed ${on}:hover:bg-(--soft-over) ${on}:active:bg-(--soft-down)`,
};

/** Look shared by {@link Button} and {@link LinkButton}. */
export interface ButtonLook {
  variant?: ButtonVariant;
  /** Square, for a lone icon. Give it an `aria-label`. */
  iconOnly?: boolean;
  /** Shown as switched on, for toggles. */
  pressed?: boolean;
}

interface Working {
  /** Why it cannot be pressed now. It stands beside the button as text, where a mouse is not needed to read it. */
  why?: string | false;
  /**
   * What it started goes on: it cannot be pressed again, and shows a spinner beside its word. Several buttons can share one
   * `busy`: then only the one that was pressed shows it. A button that has it ignores the second half of a double click.
   */
  busy?: boolean;
  /** It came a moment ago. It looks as always, but does nothing yet: the click may have been meant for what was there before. */
  waits?: boolean;
}

/** Classes for a button look; links use them too. */
export function buttonClass({ variant = "default", iconOnly, pressed }: ButtonLook, className?: string): string {
  // An icon is a sign of its own, and needs no ground.
  return cn(base, variants[variant], iconOnly && "w-8 px-0", iconOnly && variant === "quiet" && "bg-transparent", pressed && "border-fg3 bg-sel", className);
}

type Props = ButtonLook & Working & ButtonHTMLAttributes<HTMLButtonElement>;

/** A button. Defaults to `type="button"` so it never submits a form by accident. */
export const Button = forwardRef<HTMLButtonElement, Props>(function Button(
  { variant, iconOnly, pressed, why, busy, waits, className, type = "button", onClick, onKeyDown, children, ...rest },
  ref,
) {
  const id = useId();
  const [isPressed, setPressed] = useState(false);
  useEffect(() => {
    if (busy) return () => setPressed(false);
  }, [busy]);
  // Enter in a field presses none of them. Then the main one shows that it works. A menu shows it for its entries.
  const spins = useLate(Boolean(busy) && (isPressed || variant === "primary" || type === "submit" || rest["aria-haspopup"] === "menu"));
  const decides = busy !== undefined;
  const press = (e: MouseEvent<HTMLButtonElement>) => {
    if (busy || waits || (decides && e.detail > 1)) return e.preventDefault();
    if (decides) setPressed(true);
    onClick?.(e);
  };
  return (
    <>
      <button
        ref={ref}
        type={type}
        aria-pressed={pressed}
        className={buttonClass({ variant, iconOnly, pressed }, className)}
        {...rest}
        aria-disabled={busy || waits || rest["aria-disabled"]}
        aria-busy={spins || undefined}
        data-calm={(busy && (isPressed || spins)) || waits ? "" : undefined}
        onClick={press}
        onKeyDown={(e) => {
          if (decides && e.repeat && (e.key === "Enter" || e.key === " ")) e.preventDefault();
          onKeyDown?.(e);
        }}
        {...(why && { title: undefined, "aria-describedby": id })}
      >
        {spins && <span className="spin" aria-hidden />}
        {children}
      </button>
      {why && (
        <span id={id} data-why className="min-w-0 self-center text-xs text-fg2">
          {why}
        </span>
      )}
    </>
  );
});

/**
 * A button that decides something and then makes way for another one. The second half of a double click, and a key that
 * is held down, would press that one, so they do nothing.
 */
export function DecideButton({ busy = false, off = false, onDecide, ...rest }: Omit<Props, "onClick" | "onKeyDown"> & {
  /** It cannot be pressed now, for another reason than its own work. */
  off?: boolean;
  onDecide: () => void;
}) {
  return <Button {...rest} busy={busy} aria-disabled={off} onClick={() => off || onDecide()} />;
}

/** A router link that looks like a button. Hover styles apply because links are never disabled. */
export function LinkButton({ variant, iconOnly, pressed, className, ...rest }: ButtonLook & LinkProps) {
  return <Link className={buttonClass({ variant, iconOnly, pressed }, className)} {...rest} />;
}
