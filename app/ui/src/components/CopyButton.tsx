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
  iconOnly = false,
  tabIndex,
}: {
  text: string;
  label?: string;
  /** What is copied, for screen readers when several buttons say "Copy". */
  what?: string;
  variant?: ButtonVariant;
  /** Only the sign, for beside a short text. */
  iconOnly?: boolean;
  tabIndex?: number;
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
      <Button
        variant={iconOnly ? "quiet" : variant}
        iconOnly={iconOnly}
        className={iconOnly ? "h-6! w-6! align-middle" : undefined}
        tabIndex={tabIndex}
        onClick={copy}
        title={iconOnly ? `${label} ${what ?? ""}`.trim() : undefined}
        aria-label={what ? `${label} ${what}` : undefined}
      >
        <Icon name={state === "copied" ? "check" : "copy"} />
        {!iconOnly && (words[state] ?? label)}
      </Button>
      {/* A small one stands beside many texts. It speaks only after a click: a dialog leaves what can speak open to a
          screen reader, with the screen around it. */}
      <span role={iconOnly ? undefined : "status"} aria-live={iconOnly && state === "idle" ? undefined : "polite"} className="sr-only">
        {words[state]}
      </span>
    </>
  );
}
