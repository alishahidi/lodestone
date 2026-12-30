import { useEffect, useRef } from "react";
import type { CodeText } from "@/bindings";
import { Button } from "@/components/Button";
import { errorMessage } from "@/lib/errors";
import { useSaveCode } from "@/queries/code";
import { useCode } from "@/stores/code";

/** A small change by hand. What is typed is kept until it is saved or thrown away. */
export function EditFile({ projectId, file, onEnd }: { projectId: string; file: CodeText; onEnd: () => void }) {
  const edit = useCode((s) => s.desks[projectId]?.edits[file.path]);
  const change = useCode((s) => s.change);
  const save = useSaveCode(projectId);
  const box = useRef<HTMLTextAreaElement>(null);
  useEffect(() => box.current?.focus({ preventScroll: true }), []);
  // A field for text knows only one end of a line. The file gets its own back.
  const isWindows = file.text.includes("\r\n");
  const shown = edit?.text ?? file.text.replaceAll("\r\n", "\n");
  const write = (text: string | null) => change(projectId, (desk) => ({ edits: { ...desk.edits, [file.path]: text === null ? undefined : { text, stamp: edit?.stamp ?? file.stamp } } }));
  const isOld = edit !== undefined && edit.stamp !== file.stamp;
  const put = () => {
    if (!edit) return onEnd();
    void save.mutateAsync({ path: file.path, text: isWindows ? shown.replaceAll("\n", "\r\n") : shown, stamp: edit.stamp, what: "It is saved." }).then(() => (write(null), onEnd()), () => {});
  };
  const count = shown.split("\n").length;
  return (
    <>
      <div className="flex min-w-0 shrink-0 flex-wrap items-center gap-2 border-b border-line px-3 py-2">
        <Button variant="primary" busy={save.isPending} title="Ctrl+S" onClick={put}>{edit ? "Save" : "Ready"}</Button>
        <Button variant="quiet" onClick={() => (write(null), onEnd())}>{edit ? "Throw it away" : "Cancel"}</Button>
        <span className="min-w-0 text-fg2">{isOld ? "The file changed on the disk since you began. Saving is refused, so that nothing is lost: copy your text, then throw it away." : edit ? "Not saved yet. It is kept here, also when you go away." : "Change the text."}</span>
        {save.error && <p role="alert" className="basis-full wrap-anywhere text-failed">{errorMessage(save.error)}</p>}
      </div>
      <div className="editor" dir="ltr">
        <pre aria-hidden>{Array.from({ length: count }, (_, i) => i + 1).join("\n")}</pre>
        <textarea
          ref={box}
          aria-label={`Text of ${file.path}`}
          spellCheck={false}
          wrap="off"
          rows={count + 1}
          value={shown}
          onChange={(e) => write(e.target.value)}
          onKeyDown={(e) => {
            if (e.key.toLowerCase() !== "s" || !(e.ctrlKey || e.metaKey)) return;
            e.preventDefault();
            put();
          }}
        />
      </div>
    </>
  );
}
