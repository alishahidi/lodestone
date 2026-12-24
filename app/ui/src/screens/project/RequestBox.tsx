import { useId, useRef, type ReactNode, type Ref } from "react";
import { AttachButton, Attachments, useAttachments } from "@/components/Attachments";
import { useAtFiles } from "@/components/AtFiles";
import { WriteBox } from "@/components/WriteBox";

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
  const { write, list } = useAtFiles({ projects: [{ id: projectId, name: "" }], text, onChange, around: all, label: "Files of the project" });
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
          {!readOnly && list}
          <Attachments to={to} busy={readOnly} add={add} />
          <div className="flex min-w-0 flex-wrap items-center gap-2 empty:hidden">{children}</div>
        </WriteBox>
      </div>
    </section>
  );
}
