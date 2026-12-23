import { open as openFolder } from "@tauri-apps/plugin-dialog";
import { useRef, useState } from "react";
import { toast } from "sonner";
import type { Finding, FindingKind, LibraryItem } from "@/bindings";
import { Button } from "@/components/Button";
import { Field, Input } from "@/components/Field";
import { Section, SectionEmpty } from "@/components/Section";
import { StatusLabel } from "@/components/Status";
import { errorMessage, isAppError } from "@/lib/errors";
import { plural } from "@/lib/format";
import { MAX_NAME_LENGTH } from "@/lib/names";
import { useExportPack, usePackCheck } from "@/queries/sources";
import { countOf, kinds, type Kind } from "./kinds";

const found: Record<FindingKind, string> = {
  secret: "Password, key or token",
  env_value: "Value from an .env file of a project",
  private_host: "Private hostname or address",
  home_folder: "Your own folder on this computer",
};

/** What must not leave this computer, and the way to go on. */
function Blocked({ findings, onReplace }: { findings: Finding[]; onReplace: () => void }) {
  return (
    <div className="flex min-w-0 flex-col gap-3 rounded bg-warnbg p-3" role="group" aria-label="Export blocked">
      <StatusLabel status="blocked">{`Export blocked: ${plural(findings.length, "private value")} found`}</StatusLabel>
      <ul className="max-h-80 overflow-auto" tabIndex={0} aria-label="Private values">
        {findings.map((f, n) => (
          <li key={n} className="li">
            <div className="min-w-0">
              <p>{found[f.kind]}</p>
              <p className="wrap-anywhere text-xs text-fg2">{`${f.item}: ${f.place}, line ${f.line}`}</p>
            </div>
          </li>
        ))}
      </ul>
      <div>
        <Button onClick={onReplace}>{`Replace ${findings.length === 1 ? "it" : `all ${findings.length}`} with placeholders`}</Button>
      </div>
      <p className="text-fg2">Only the pack gets them, such as {"${HOST}"}. Your library stays as it is.</p>
    </div>
  );
}

/** Writes the library, or some kinds of it, as a folder for other people. */
export function Export({ workspaceId, name: workspace, items }: { workspaceId: string; name: string; items: LibraryItem[] }) {
  const own = items.filter((i) => !i.project_id && i.enabled);
  const counts = kinds.map(({ kind }) => ({ kind, n: own.filter((i) => i.body.kind === kind).length })).filter((k) => k.n > 0);
  const [typed, setTyped] = useState<string | null>(null);
  const name = typed ?? `${workspace} library`;
  // Documents say a lot about a company, so somebody has to choose them.
  const [left, setLeft] = useState<Kind[]>(["context"]);
  const chosen = counts.map((k) => k.kind).filter((k) => !left.includes(k));
  const check = usePackCheck(workspaceId, chosen);
  const run = useExportPack(workspaceId);
  const [placeholders, setPlaceholders] = useState(false);
  const exportButton = useRef<HTMLButtonElement>(null);
  const setHidden = (on: boolean) => {
    setPlaceholders(on);
    // What was pressed is gone then.
    exportButton.current?.focus();
  };
  const findings = check.data?.findings ?? [];
  const blocked = findings.length > 0 && !placeholders;
  const exists = isAppError(run.error) && run.error.code === "pack_exists";
  const canExport = chosen.length > 0 && name.trim() !== "" && check.isSuccess && !blocked && !run.isPending;

  const flip = (kind: Kind, on: boolean) => {
    run.reset();
    // Yes was said to what was shown, and now there can be more.
    setPlaceholders(false);
    setLeft(on ? left.filter((k) => k !== kind) : [...left, kind]);
  };
  const write = (folder: string, replace: boolean) => run.mutate({ kinds: chosen, name, folder, placeholders, replace });
  const choose = async () => {
    if (!canExport) return;
    try {
      const folder = await openFolder({ directory: true, multiple: false, title: "Choose where the pack goes" });
      if (typeof folder === "string") write(folder, false);
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };

  return (
    <Section title="Export this library">
      {counts.length === 0 ? (
        <SectionEmpty>The library is empty, so there is nothing to export yet.</SectionEmpty>
      ) : (
        <div className="flex min-w-0 flex-col gap-4 pt-3">
          <Field label="Pack name">
            {({ id }) => (
              <Input
                id={id}
                value={name}
                maxLength={MAX_NAME_LENGTH}
                onChange={(e) => {
                  run.reset();
                  setTyped(e.target.value);
                }}
              />
            )}
          </Field>
          <fieldset className="flex min-w-0 flex-col">
            <legend className="sr-only">What goes into the pack</legend>
            {counts.map(({ kind, n }) => (
              <label key={kind} className="ck">
                <input type="checkbox" checked={!left.includes(kind)} onChange={(e) => flip(kind, e.target.checked)} />
                {countOf(kind, n)}
              </label>
            ))}
          </fieldset>
          {blocked && <Blocked findings={findings} onReplace={() => setHidden(true)} />}
          {placeholders && findings.length > 0 && (
            <p className="text-fg2">
              {`${plural(findings.length, "private value")} will be a placeholder in the pack. Your library stays as it is. `}
              <button type="button" className="lk" onClick={() => setHidden(false)}>
                Show {findings.length === 1 ? "it" : "them"}
              </button>
            </p>
          )}
          {check.isError && (
            <div className="band" role="alert">
              <span className="min-w-0 flex-1">{errorMessage(check.error)}</span>
              <Button onClick={() => void check.refetch()}>Try again</Button>
            </div>
          )}
          {run.isError && (
            <div className="band" role="alert">
              <span className="min-w-0 flex-1 wrap-anywhere">
                {errorMessage(run.error)}
                {exists && " Its files are replaced, and copies are kept in .lodestone/backups there."}
              </span>
              {exists && run.variables && <Button onClick={() => write(run.variables.folder, true)}>Replace it</Button>}
            </div>
          )}
          {run.data && (
            <p role="status" className="wrap-anywhere">
              <StatusLabel status="done">Pack written</StatusLabel> <span className="text-fg2">{run.data}</span>
            </p>
          )}
          <div>
            <Button ref={exportButton} variant="primary" aria-disabled={!canExport} onClick={() => void choose()}>
              {run.isPending ? "Exporting" : check.isPending && chosen.length > 0 ? "Checking for secrets" : "Choose a folder and export"}
            </Button>
          </div>
          <p className="text-fg2">
            The pack is a folder with readable files. Put it into git or send it to somebody. Items that are switched off, and those
            of one project only, do not go with it.
          </p>
        </div>
      )}
    </Section>
  );
}
