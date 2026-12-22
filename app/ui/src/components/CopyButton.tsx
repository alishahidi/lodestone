import { useEffect, useState } from "react";
import { Button, type ButtonVariant } from "./Button";
import { Icon } from "./Icon";

const words = { idle: null, copied: "Copied", failed: "Could not copy" } as const;

/** Copies `text` and says so for a moment. */
export function CopyButton({
  text,
  label = "Copy",
  what,
  variant,
}: {
  text: string;
  label?: string;
  /** What is copied, for screen readers when several buttons say "Copy". */
  what?: string;
  variant?: ButtonVariant;
}) {
  const [state, setState] = useState<keyof typeof words>("idle");
  useEffect(() => {
    if (state === "idle") return;
    const t = setTimeout(() => setState("idle"), 1500);
    return () => clearTimeout(t);
  }, [state]);

  async function copy() {
    try {
      await navigator.clipboard.writeText(text);
      setState("copied");
    } catch {
      setState("failed");
    }
  }

  return (
    <>
      <Button variant={variant} onClick={copy} aria-label={what ? `${label} ${what}` : undefined}>
        <Icon name={state === "copied" ? "check" : "copy"} />
        {words[state] ?? label}
      </Button>
      <span role="status" className="sr-only">
        {words[state]}
      </span>
    </>
  );
}
