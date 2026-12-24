import { useState, type RefObject } from "react";
import { Button } from "@/components/Button";
import { useFilesLike } from "@/queries/attach";

/** The word after an `@` in which the user writes now, or null. */
export function wordAfterAt(text: string, caret: number): string | null {
  return /(?:^|[\s("'])@([^\s@]*)$/.exec(text.slice(0, caret))?.[1] ?? null;
}

/**
 * Finds files by what stands after an `@` in the box inside `around`. `label` names the projects in which it looks; with
 * more than one, the name of the project is written beside the file.
 */
export function useAtFiles({ projects, text, onChange, around, label }: {
  projects: { id: string; name: string }[];
  text: string;
  onChange: (text: string) => void;
  around: RefObject<HTMLElement | null>;
  label: string;
}) {
  const [at, setAt] = useState<{ word: string; caret: number } | null>(null);
  const found = useFilesLike(projects.map((p) => p.id), at?.word ?? null);
  const box = () => around.current?.querySelector("textarea");
  const nameOf = (id: string) => (projects.length > 1 ? projects.find((p) => p.id === id)?.name : undefined);

  /** Takes the place of `onChange` of the box. */
  const write = (words: string) => {
    const caret = box()?.selectionStart ?? words.length;
    const word = wordAfterAt(words, caret);
    setAt(word === null ? null : { word, caret });
    onChange(words);
  };
  const take = (file: string) => {
    if (!at) return;
    onChange(`${text.slice(0, at.caret - at.word.length - 1)}@${file} ${text.slice(at.caret).trimStart()}`);
    setAt(null);
    box()?.focus();
  };
  const list = at && found.length > 0 && (
    <ul aria-label={label} className="flex min-w-0 flex-wrap gap-1">
      {found.map(({ project, path }) => {
        const name = nameOf(project);
        return (
          <li key={`${project} ${path}`} className="min-w-0">
            <Button className="max-w-full" onClick={() => take(name ? `${path} (${name})` : path)}>
              <span dir="auto" className="truncate">{path}</span>
              {name && <span className="text-xs text-fg3">{name}</span>}
            </Button>
          </li>
        );
      })}
    </ul>
  );
  return { write, list };
}
