import { useState, type FormEvent } from "react";
import type { BudgetRules } from "@/bindings";
import { Field, Input, Switch } from "@/components/Field";
import { Section } from "@/components/Section";
import { errorMessage } from "@/lib/errors";
import { useSetBudgetRules } from "@/queries/hooks";

const fields = [
  { key: "warn_pct", label: "Warn at" },
  { key: "pause_pct", label: "Pause at" },
  { key: "stop_pct", label: "Stop at" },
] as const;

type Typed = Partial<Record<(typeof fields)[number]["key"], string>>;

/** "70%" or "70" → 70. */
function parsePercent(text: string): number | null {
  const match = /^(\d{1,3})\s*%?$/.exec(text.trim());
  return match ? Number(match[1]) : null;
}

/** What happens near a limit. Saved when the user leaves a field or presses Enter. */
export function Thresholds({ rules }: { rules: BudgetRules }) {
  const save = useSetBudgetRules();
  // Only what was typed: the rest shows what is saved.
  const [typed, setTyped] = useState<Typed>({});
  const [problem, setProblem] = useState<string | null>(null);

  function commit() {
    const next = { ...rules };
    for (const { key } of fields) {
      const text = typed[key];
      if (text === undefined) continue;
      const value = parsePercent(text);
      if (value === null || value < 1 || value > 100) return setProblem("Use percentages from 1 to 100.");
      next[key] = value;
    }
    setProblem(null);
    if (fields.every(({ key }) => next[key] === rules[key])) return setTyped({});
    // What does not fit together stays on the screen, with the reason.
    save.mutate(next, { onSuccess: () => setTyped({}) });
  }

  const error = problem ?? (save.error ? errorMessage(save.error) : null);
  return (
    <Section title="Thresholds">
      <form
        className="grid grid-cols-3 gap-4 py-3"
        onSubmit={(e: FormEvent) => {
          e.preventDefault();
          commit();
        }}
      >
        {fields.map(({ key, label }) => (
          <Field key={key} label={label}>
            {({ id }) => (
              <Input
                id={id}
                className="w-full"
                inputMode="numeric"
                autoComplete="off"
                aria-invalid={error !== null && typed[key] !== undefined}
                value={typed[key] ?? `${rules[key]}%`}
                onChange={(e) => setTyped({ ...typed, [key]: e.target.value })}
                onBlur={commit}
              />
            )}
          </Field>
        ))}
        {/* A form with more than one field needs a button for the Enter key. */}
        <button type="submit" hidden />
      </form>
      {error && (
        <p role="alert" className="pb-3 text-xs text-failed">
          {error}
        </p>
      )}
      <div className="flex min-w-0 items-center gap-2">
        <span className="min-w-0 flex-1">Step down to a cheaper model near a limit</span>
        <Switch
          label="Step down to a cheaper model near a limit"
          checked={rules.step_down ?? true}
          disabled={save.isPending}
          onChange={(step_down) => save.mutate({ ...rules, step_down })}
        />
      </div>
    </Section>
  );
}
