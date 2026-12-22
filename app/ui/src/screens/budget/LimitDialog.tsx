import { useId, useState, type FormEvent } from "react";
import { Button } from "@/components/Button";
import { Dialog } from "@/components/Dialog";
import { Field, Input } from "@/components/Field";
import { errorMessage } from "@/lib/errors";
import { formatTokens, parseTokens } from "@/lib/format";
import { useSetLimit } from "@/queries/hooks";
import type { NamedLimit } from "./Limits";

/** 2000000 → "2M", so that it can be changed as it was typed. */
function asTyped(tokens: number): string {
  if (tokens % 10_000 === 0 && tokens >= 1_000_000) return `${tokens / 1_000_000}M`;
  return tokens % 1_000 === 0 ? `${tokens / 1_000}k` : String(tokens);
}

/**
 * Sets, changes or removes one limit. Mount it only while it is open, with the limit as it was when the user opened it:
 * budgets are read again all the time, and what is typed must not end up in another limit.
 */
export function LimitDialog({ limit: { row, label, about }, onClose }: { limit: NamedLimit; onClose: () => void }) {
  const [text, setText] = useState(row.limit ? asTyped(row.limit.limit) : "");
  const save = useSetLimit();
  const formId = useId();
  const tokens = parseTokens(text);
  const set = (value: number | null) =>
    save.mutate({ scope: row.scope, scopeId: row.scope_id ?? null, tokens: value }, { onSuccess: onClose });

  function submit(e: FormEvent) {
    e.preventDefault();
    if (tokens !== null) set(tokens);
  }

  const example = `For example 2M or 400k. ${formatTokens(row.used)} ${row.used === 1 ? "is" : "are"} used so far.`;
  const typed = tokens !== null && `${tokens.toLocaleString("en")} tokens. ${Math.floor((row.used * 100) / tokens)}% of that is used so far.`;
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      busy={save.isPending}
      title={`Limit: ${label}`}
      description={about}
      footer={
        <>
          {row.limit && (
            <Button variant="quiet" className="mr-auto" onClick={() => set(null)} disabled={save.isPending}>
              Remove limit
            </Button>
          )}
          <Button variant="quiet" onClick={onClose} disabled={save.isPending}>
            Cancel
          </Button>
          <Button variant="primary" type="submit" form={formId} disabled={save.isPending || tokens === null}>
            Save
          </Button>
        </>
      }
    >
      <form id={formId} onSubmit={submit}>
        <Field label="Tokens" hint={typed || example} error={save.error ? errorMessage(save.error) : null}>
          {({ id, describedBy, invalid }) => (
            <Input
              id={id}
              aria-describedby={describedBy}
              aria-invalid={invalid}
              value={text}
              autoComplete="off"
              placeholder="2M"
              onChange={(e) => setText(e.target.value)}
            />
          )}
        </Field>
      </form>
    </Dialog>
  );
}
