import { useState, type RefObject } from "react";
import { Button } from "@/components/Button";
import { slashes, wordAfterSlash } from "@/lib/intent";
import { useLibraryItems } from "@/queries/library";

const MOST = 8;

/** Finds commands and items of the library by what stands after a `/` in the box inside `around`. */
export function useSlash({ workspaceId, text, onChange, around }: { workspaceId: string; text: string; onChange: (text: string) => void; around: RefObject<HTMLElement | null> }) {
  const [at, setAt] = useState<{ word: string; caret: number } | null>(null);
  const items = useLibraryItems(workspaceId).data ?? [];
  const box = () => around.current?.querySelector("textarea");
  const write = (words: string) => {
    const caret = box()?.selectionStart ?? words.length;
    const word = wordAfterSlash(words, caret);
    setAt(word === null ? null : { word: word.toLowerCase(), caret });
    onChange(words);
  };
  const isFirst = at !== null && text.slice(0, at.caret - at.word.length - 1).trim() === "";
  const all = [
    // A command says what the whole message is, so it stands first.
    ...(isFirst ? slashes.map((s) => ({ name: s.word, what: s.what })) : []),
    ...items.filter((i) => i.enabled && i.body.kind !== "rule" && i.body.kind !== "hook").map((i) => ({ name: i.name, what: `${i.body.kind.replace("_", " ")} of your library` })),
  ];
  const found = at ? all.filter((o) => o.name.toLowerCase().startsWith(at.word)).slice(0, MOST) : [];
  const take = (name: string) => {
    if (!at) return;
    onChange(`${text.slice(0, at.caret - at.word.length - 1)}/${name} ${text.slice(at.caret).trimStart()}`);
    setAt(null);
    box()?.focus();
  };
  const list = found.length > 0 && (
    <ul aria-label="Commands and library" className="flex min-w-0 flex-wrap gap-1">
      {found.map(({ name, what }) => (
        <li key={`${name} ${what}`} className="min-w-0">
          <Button className="max-w-full" onClick={() => take(name)}>
            <span className="truncate">/{name}</span>
            <span className="truncate text-xs text-fg3">{what}</span>
          </Button>
        </li>
      ))}
    </ul>
  );
  return { write, list };
}
