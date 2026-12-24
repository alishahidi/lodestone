import type { ReactNode } from "react";
import type { Project } from "@/bindings";
import { Button } from "@/components/Button";
import { Switch } from "@/components/Field";
import { errorMessage } from "@/lib/errors";
import { useSetting, type SettingsChange } from "@/queries/hooks";

/** One setting in a line: what it is, what is wrong with it, and its control at the right. */
export function SettingRow({ label, text, id, error, children }: { label: string; text?: string; id?: string; error?: ReactNode; children: ReactNode }) {
  return (
    <div className="li flex-wrap">
      <span className="min-w-0 flex-1 basis-60">
        {id ? (
          <label htmlFor={id} className="block">
            {label}
          </label>
        ) : (
          <span className="block">{label}</span>
        )}
        {text && <span id={id && `${id}-text`} className="block text-xs text-fg2">{text}</span>}
        {error && (
          <span id={id && `${id}-error`} role="alert" className="block text-xs text-failed wrap-anywhere">
            {error}
          </span>
        )}
      </span>
      {children}
    </div>
  );
}

/** Why a setting that is saved at once was not. */
export const notChanged = (error: unknown) => (error ? `It was not changed. ${errorMessage(error)}` : null);

/** A setting that is on or off. It is saved at once. */
export function SettingSwitch({ project, label, text, checked, change }: { project: Project; label: string; text: string; checked: boolean; change: (on: boolean) => SettingsChange }) {
  const setting = useSetting(project, checked, change);
  return (
    <SettingRow label={label} text={text} error={notChanged(setting.error)}>
      <Switch label={label} checked={setting.value} onChange={(on) => setting.save(on)} />
    </SettingRow>
  );
}

/** Says that something was saved, for the eye and for a screen reader. */
export const Saved = () => <span className="appear text-done">Saved.</span>;

/** The end of a form: its button, and how saving went. */
export function SaveLine({ cannot, why, busy, isSaved, error }: {
  cannot: boolean;
  /** What is in the way, when it is not that nothing is changed. */
  why?: string | null;
  busy: boolean;
  isSaved: boolean;
  error: unknown;
}) {
  // What is typed stays as a draft, so it looks saved. Who leaves now has to know that it does not count.
  const isOpen = !cannot && !busy && !error;
  return (
    <div className="flex flex-wrap items-center gap-3">
      {/* Not `disabled`: that would lose the focus. */}
      <Button type="submit" variant={isOpen ? "primary" : "default"} busy={busy} aria-disabled={cannot}>
        Save
      </Button>
      <span role="status" className="text-xs text-fg2">
        {isSaved ? <Saved /> : isOpen ? <span className="text-human">Not saved yet.</span> : cannot && !busy && !error && (why ?? "Nothing is changed.")}
      </span>
      {Boolean(error) && (
        <span role="alert" className="text-xs text-failed wrap-anywhere">
          It was not saved. {errorMessage(error)}
        </span>
      )}
    </div>
  );
}
