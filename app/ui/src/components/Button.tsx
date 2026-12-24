import { forwardRef, useId, type ButtonHTMLAttributes } from "react";
import { Link, type LinkProps } from "react-router";
import { cn } from "@/lib/cn";

/** How a button looks. `quiet` has no border; the danger variants are for destructive actions. */
export type ButtonVariant = "default" | "primary" | "quiet" | "danger" | "quietDanger";

const base =
  "inline-flex h-8 shrink-0 cursor-pointer items-center justify-center gap-2 whitespace-nowrap rounded border px-3 transition-colors duration-150 ease-out disabled:cursor-not-allowed disabled:opacity-55 aria-disabled:cursor-not-allowed aria-disabled:opacity-55";
const variants: Record<ButtonVariant, string> = {
  default: "border-line2 text-fg enabled:hover:border-fg3 enabled:hover:bg-raise enabled:active:bg-over",
  primary:
    "border-fill bg-fill font-bold text-onfill enabled:hover:border-transparent enabled:hover:bg-[color-mix(in_srgb,var(--fill)_94%,#fff)]",
  quiet: "border-transparent text-fg2 enabled:hover:bg-raise enabled:hover:text-fg enabled:active:bg-over",
  danger: "border-line2 text-failed enabled:hover:border-fg3 enabled:hover:bg-raise",
  quietDanger: "border-transparent text-failed enabled:hover:bg-raise",
};

/** Look shared by {@link Button} and {@link LinkButton}. */
export interface ButtonLook {
  variant?: ButtonVariant;
  /** Square, for a lone icon. Give it an `aria-label`. */
  iconOnly?: boolean;
  /** Shown as switched on, for toggles. */
  pressed?: boolean;
}

interface Why {
  /** Why it cannot be pressed now. It stands beside the button as text, where a mouse is not needed to read it. */
  why?: string | false;
}

/** Classes for a button look; links use them too. */
export function buttonClass({ variant = "default", iconOnly, pressed }: ButtonLook, className?: string): string {
  return cn(base, variants[variant], iconOnly && "w-8 px-0", pressed && "border-fg3 bg-sel", className);
}

/** A button. Defaults to `type="button"` so it never submits a form by accident. */
export const Button = forwardRef<HTMLButtonElement, ButtonLook & Why & ButtonHTMLAttributes<HTMLButtonElement>>(
  function Button({ variant, iconOnly, pressed, why, className, type = "button", ...rest }, ref) {
    const id = useId();
    const button = (
      <button
        ref={ref}
        type={type}
        aria-pressed={pressed}
        className={buttonClass({ variant, iconOnly, pressed }, className)}
        {...rest}
        {...(why && { title: undefined, "aria-describedby": id })}
      />
    );
    return (
      <>
        {button}
        {why && (
          <span id={id} className="min-w-0 self-center text-xs text-fg2">
            {why}
          </span>
        )}
      </>
    );
  },
);

/**
 * A button that decides something and then makes way for another one. The second half of a double click, and a key that
 * is held down, would press that one, so they do nothing.
 */
export function DecideButton({ busy = false, onDecide, ...rest }: ButtonLook & Omit<ButtonHTMLAttributes<HTMLButtonElement>, "onClick" | "onKeyDown"> & {
  /** Something is decided now. */
  busy?: boolean;
  onDecide: () => void;
}) {
  return (
    <Button
      {...rest}
      aria-disabled={busy}
      onKeyDown={(e) => e.repeat && e.preventDefault()}
      onClick={(e) => !busy && e.detail < 2 && onDecide()}
    />
  );
}

/** A router link that looks like a button. Hover styles apply because links are never disabled. */
export function LinkButton({ variant, iconOnly, pressed, className, ...rest }: ButtonLook & LinkProps) {
  return (
    <Link
      className={cn(
        buttonClass({ variant, iconOnly, pressed }, className),
        // The filled one keeps its fill, or its light text could not be read on the pale ground.
        variant === "primary" ? "hover:border-transparent hover:bg-[color-mix(in_srgb,var(--fill)_94%,#fff)]" : "hover:bg-raise",
        variant === "quiet" && "hover:text-fg",
      )}
      {...rest}
    />
  );
}
