import { useState, type MouseEvent } from "react";
import { Button, type ButtonVariant } from "./Button";

/** A button for what cannot be taken back. The first click asks, the second one does it. */
export function SureButton({ children, sure, label, variant = "quietDanger", busy = false, off = false, title, onConfirm }: {
  children: string;
  /** What the button says when it asks. */
  sure: string;
  /** What it is for a screen reader, when there are several of them. */
  label?: string;
  variant?: ButtonVariant;
  /** What it started goes on. */
  busy?: boolean;
  /** It cannot be pressed now, for another reason than its own work. */
  off?: boolean;
  title?: string;
  onConfirm: () => void;
}) {
  const [isAsking, setIsAsking] = useState(false);
  const press = (e: MouseEvent) => {
    // The second half of a double click is no answer.
    if (off || e.detail > 1) return;
    if (isAsking) onConfirm();
    setIsAsking(!isAsking);
  };
  return (
    <Button
      variant={variant}
      busy={busy}
      aria-disabled={off}
      title={title}
      aria-label={label && `${label}${isAsking ? `: ${sure}` : ""}`}
      onClick={press}
      onBlur={() => setIsAsking(false)}
    >
      {isAsking ? sure : children}
    </Button>
  );
}
