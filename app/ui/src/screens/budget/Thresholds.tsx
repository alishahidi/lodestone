import { useId, useState } from "react";
import type { BudgetRules } from "@/bindings";
import { Field, Input, Switch } from "@/components/Field";
import { Section } from "@/components/Section";
import { errorMessage } from "@/lib/errors";
import { useChangeBudgetRules } from "@/queries/hooks";

const fields = [
  { key: "warn_pct", label: "Warn at" },
  { key: "pause_pct", label: "Pause at" },
  { key: "stop_pct", label: "Stop at" },
] as const;

type Key = (typeof fields)[number]["key"];
type Typed = Partial<Record<Key, string>>;

/** Why something was not saved, and the fields it is about. */
interface Problem {
  text: string;
  keys: Key[];
}

/** "70%" or "70" → 70. Null when it is not a percentage from 1 to 100. */
function parsePercent(text: string): number | null {
  const match = /^(\d{1,3})\s*%?$/.exec(text.trim());
  const value = Number(match?.[1]);
  return value >= 1 && value <= 100 ? value : null;
}

/** The three percentages. Saved when the user leaves a field or presses Enter. */
function Percentages({ rules }: { rules: BudgetRules }) {
  const save = useChangeBudgetRules();
  // Only what was typed: the rest shows what is saved.
  const [typed, setTyped] = useState<Typed>({});
  const [problem, setProblem] = useState<Problem | null>(null);
  const problemId = useId();

  async function commit() {
    const keys = fields.map((f) => f.key).filter((key) => typed[key] !== undefined);
    if (keys.length === 0) return;
    const values = keys.map((key) => [key, parsePercent(typed[key] ?? "")] as const);
    const wrong = values.filter(([, value]) => value === null).map(([key]) => key);
    if (wrong.length > 0) return setProblem({ text: "Use percentages from 1 to 100.", keys: wrong });
    try {
      const same = values.every(([key, value]) => value === rules[key]);
      if (!same || save.isPending) await save.mutateAsync(Object.fromEntries(values));
      setProblem(null);
      // What was typed meanwhile stays.
      setTyped((now) => Object.fromEntries(Object.entries(now).filter(([key, text]) => text !== typed[key as Key])));
    } catch (error) {
      // What does not fit together stays on the screen, with the reason.
      setProblem({ text: errorMessage(error), keys });
    }
  }

  return (
    <>
      <form
        className="grid grid-cols-3 gap-4 py-3"
        onSubmit={(e) => {
          e.preventDefault();
          void commit();
        }}
      >
        {fields.map(({ key, label }) => {
          const invalid = problem?.keys.includes(key) ?? false;
          return (
            <Field key={key} label={label}>
              {({ id }) => (
                <Input
                  id={id}
                  className="w-full"
                  inputMode="numeric"
                  autoComplete="off"
                  aria-invalid={invalid}
                  aria-describedby={invalid ? problemId : undefined}
                  value={typed[key] ?? `${rules[key]}%`}
                  onChange={(e) => setTyped({ ...typed, [key]: e.target.value })}
                  onBlur={() => void commit()}
                />
              )}
            </Field>
          );
        })}
        {/* A form with more than one field needs a button for the Enter key. */}
        <button type="submit" hidden />
      </form>
      {problem && (
        <p id={problemId} role="alert" className="pb-3 text-xs text-failed">
          {problem.text}
        </p>
      )}
    </>
  );
}

function StepDown({ rules }: { rules: BudgetRules }) {
  const save = useChangeBudgetRules();
  /** What the user chose, until it is saved and read again. The switch stays usable meanwhile. */
  const [chosen, setChosen] = useState<boolean | null>(null);
  const on = chosen ?? rules.step_down ?? true;
  const label = "Step down to a cheaper model near a limit";
  return (
    <>
      <div className="flex min-w-0 items-center gap-2">
        <span className="min-w-0 flex-1">{label}</span>
        <Switch
          label={label}
          checked={on}
          onChange={(step_down) => {
            setChosen(step_down);
            save.mutate({ step_down }, { onSettled: () => setChosen(null) });
          }}
        />
      </div>
      {save.error && (
        <p role="alert" className="pt-2 text-xs text-failed">
          {errorMessage(save.error)}
        </p>
      )}
    </>
  );
}

/** What happens near a limit. */
export function Thresholds({ rules }: { rules: BudgetRules }) {
  return (
    <Section title="Thresholds">
      <Percentages rules={rules} />
      <StepDown rules={rules} />
    </Section>
  );
}
