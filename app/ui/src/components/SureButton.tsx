import { useState, type MouseEvent } from "react";
import { Button, type ButtonVariant } from "./Button";

/** A button for what cannot be taken back. The first click asks, the second one does it. */
export function SureButton({ children, sure, label, variant = "quietDanger", busy = false, onConfirm }: {
  children: string;
  /** What the button says when it asks. */
  sure: string;
  /** What it is for a screen reader, when there are several of them. */
  label?: string;
  variant?: ButtonVariant;
  busy?: boolean;
  onConfirm: () => void;
}) {
  const [isAsking, setIsAsking] = useState(false);
  const press = (e: MouseEvent) => {
    // The second half of a double click is no answer.
    if (busy || e.detail > 1) return;
    if (isAsking) onConfirm();
    setIsAsking(!isAsking);
  };
  return (
    <Button
      variant={variant}
      aria-disabled={busy}
      aria-label={label && `${label}${isAsking ? `: ${sure}` : ""}`}
      onClick={press}
      // A key that is held down repeats by itself, and that is no answer either.
      onKeyDown={(e) => e.repeat && e.preventDefault()}
      onBlur={() => setIsAsking(false)}
    >
      {isAsking ? sure : children}
    </Button>
  );
}
