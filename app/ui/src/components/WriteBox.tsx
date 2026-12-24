import { useImperativeHandle, useLayoutEffect, useRef, type ClipboardEvent, type KeyboardEvent, type ReactNode, type Ref } from "react";
import { cn } from "@/lib/cn";
import { Textarea } from "./Field";

/** From this part of the limit on, the box counts. */
const NEAR = 0.8;

/** The key that sends, written beside the button that it presses. */
export const SendKey = () => (
  <span aria-hidden className="shrink-0 text-xs text-fg3">
    Ctrl+Enter
  </span>
);

/**
 * The one box for longer words: a request, a message, what should be different. It grows with its text up to half of the
 * window. Ctrl+Enter presses the button that has `data-send`, or calls `onSend`. The words live with whoever shows it.
 */
export function WriteBox({ value, onChange, onSend, enterSends = false, limit, error, readOnly, rows = 3, className, inputRef, onPaste, children, ...ids }: {
  value: string;
  onChange: (text: string) => void;
  onSend?: () => void;
  /** Enter alone sends too, and Shift+Enter begins a new line: for short messages. */
  enterSends?: boolean;
  /** Most characters that are taken. */
  limit?: number;
  error?: string | null;
  readOnly?: boolean;
  rows?: number;
  className?: string;
  inputRef?: Ref<HTMLTextAreaElement>;
  onPaste?: (e: ClipboardEvent<HTMLTextAreaElement>) => void;
  /** What stands below: notes and buttons. */
  children?: ReactNode;
  id?: string;
  placeholder?: string;
  "aria-label"?: string;
  "aria-labelledby"?: string;
  "aria-describedby"?: string;
}) {
  const box = useRef<HTMLTextAreaElement>(null);
  const all = useRef<HTMLDivElement>(null);
  useImperativeHandle(inputRef, () => box.current as HTMLTextAreaElement, []);
  useLayoutEffect(() => {
    const own = box.current;
    if (!own) return;
    own.style.height = "auto";
    // The border is not part of what scrolls.
    if (own.scrollHeight > 0) own.style.height = `${own.scrollHeight + 2}px`;
  }, [value, rows]);

  const keys = (e: KeyboardEvent) => {
    if (e.key !== "Enter" || e.nativeEvent.isComposing) return;
    const isAsked = e.ctrlKey || e.metaKey || (enterSends && !e.shiftKey && !e.altKey);
    if (!isAsked) return;
    e.preventDefault();
    if (onSend) onSend();
    else all.current?.querySelector<HTMLButtonElement>("button[data-send]:not([aria-disabled=true])")?.click();
  };
  const isNear = limit !== undefined && value.length >= limit * NEAR;
  return (
    <div ref={all} className="flex min-w-0 flex-1 flex-col gap-2">
      <Textarea
        ref={box}
        rows={rows}
        className={cn("max-h-[50vh]", className)}
        value={value}
        maxLength={limit}
        readOnly={readOnly}
        aria-invalid={error ? true : undefined}
        aria-keyshortcuts="Control+Enter"
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={keys}
        onPaste={onPaste}
        {...ids}
      />
      {isNear && (
        <p role="status" className={cn("text-xs", value.length >= limit ? "text-human" : "text-fg3")}>
          {`${value.length} of ${limit} characters`}
        </p>
      )}
      {error && (
        <p role="alert" className="text-xs text-failed wrap-anywhere">
          {error}
        </p>
      )}
      {children}
    </div>
  );
}
