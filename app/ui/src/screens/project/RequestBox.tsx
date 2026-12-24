import { useId, useRef, useState, type ReactNode, type Ref } from "react";
import { AttachButton, Attachments, useAttachments } from "@/components/Attachments";
import { Button } from "@/components/Button";
import { WriteBox } from "@/components/WriteBox";
import { useFilesLike } from "@/queries/attach";

/** The word after an `@` in which the user writes now, or null. */
export function wordAfterAt(text: string, caret: number): string | null {
  return /(?:^|[\s("'])@([^\s@]*)$/.exec(text.slice(0, caret))?.[1] ?? null;
}

/** Where the user says what to build, with its files, and a row of notes and buttons below. */
export function RequestBox({
  projectId,
  text,
  onChange,
  readOnly,
  inputRef,
  children,
}: {
  projectId: string;
  text: string;
  onChange: (text: string) => void;
  /** While the request is being sized. */
  readOnly: boolean;
  inputRef?: Ref<HTMLTextAreaElement>;
  children: ReactNode;
}) {
  const id = useId();
  const all = useRef<HTMLDivElement>(null);
  const to = { kind: "project", id: projectId } as const;
  const { add, paste, isOver } = useAttachments(to, readOnly);
  const [at, setAt] = useState<{ word: string; caret: number } | null>(null);
  const found = useFilesLike(projectId, at?.word ?? null).data ?? [];

  const write = (words: string) => {
    const caret = all.current?.querySelector("textarea")?.selectionStart ?? words.length;
    const word = wordAfterAt(words, caret);
    setAt(word === null ? null : { word, caret });
    onChange(words);
  };
  const take = (path: string) => {
    if (!at) return;
    onChange(`${text.slice(0, at.caret - at.word.length)}${path} ${text.slice(at.caret).trimStart()}`);
    setAt(null);
    all.current?.querySelector("textarea")?.focus();
  };
  return (
    <section className="flex min-w-0 flex-col gap-2" aria-labelledby={id}>
      <div className="flex min-w-0 items-center gap-2">
        <h2 id={id} className="min-w-0 flex-1 text-base font-bold">
          What do you want to build or change?
        </h2>
        <AttachButton busy={readOnly} add={add} isOver={isOver} />
      </div>
      <div ref={all} className="flex min-w-0">
        <WriteBox
          inputRef={inputRef}
          rows={4}
          value={text}
          readOnly={readOnly}
          onChange={write}
          onPaste={paste}
          aria-labelledby={id}
          placeholder="Send customers a reminder three days before an invoice is due"
        >
          {at && found.length > 0 && !readOnly && (
            <ul aria-label="Files of the project" className="flex min-w-0 flex-wrap gap-1">
              {found.map((path) => (
                <li key={path} className="min-w-0">
                  <Button className="max-w-full" onClick={() => take(path)}>
                    <span className="truncate">{path}</span>
                  </Button>
                </li>
              ))}
            </ul>
          )}
          <Attachments to={to} busy={readOnly} add={add} />
          <div className="flex min-w-0 flex-wrap items-center gap-2 empty:hidden">{children}</div>
        </WriteBox>
      </div>
    </section>
  );
}
