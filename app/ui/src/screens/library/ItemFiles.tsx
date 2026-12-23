import type { MouseEvent } from "react";
import type { ItemFile } from "@/bindings";
import { Button } from "@/components/Button";
import { Icon } from "@/components/Icon";
import { plural } from "@/lib/format";

/** The files that belong to a skill or a hook. They are read here, and changed where they come from. */
export function ItemFiles({ files, title, onChange }: {
  files: ItemFile[];
  title: string;
  onChange: (files: ItemFile[]) => void;
}) {
  if (files.length === 0) return null;
  const remove = (file: ItemFile, { currentTarget }: MouseEvent<HTMLButtonElement>) => {
    // The button goes with its file, so the keyboard goes to the next one, or to the text above.
    const row = currentTarget.closest("li");
    const next = (row?.nextElementSibling ?? row?.previousElementSibling)?.querySelector("button");
    (next ?? currentTarget.closest("form")?.querySelector("textarea"))?.focus();
    onChange(files.filter((f) => f !== file));
  };
  return (
    <section className="flex min-w-0 flex-col" aria-label={title}>
      <h3 className="text-xs text-fg2">{`${title}: ${plural(files.length, "file")}`}</h3>
      <ul>
        {files.map((file) => (
          <li key={file.path} className="li items-start!">
            <details className="min-w-0 flex-1">
              <summary className="cursor-pointer py-1 wrap-anywhere">
                {file.path}
                {file.executable && <span className="text-xs text-fg3">, a program</span>}
              </summary>
              <pre className="code max-h-80 overflow-auto" tabIndex={0}>
                {file.text || "This file is empty."}
              </pre>
            </details>
            <Button
              variant="quiet"
              iconOnly
              aria-label={`Remove ${file.path}`}
              title={`Remove ${file.path}`}
              onClick={(e) => remove(file, e)}
            >
              <Icon name="x" />
            </Button>
          </li>
        ))}
      </ul>
    </section>
  );
}
