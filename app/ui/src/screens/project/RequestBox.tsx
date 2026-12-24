import { useId, useRef, type ReactNode, type Ref } from "react";
import type { Project } from "@/bindings";
import { AttachButton, Attachments, useAttachments } from "@/components/Attachments";
import { useAtFiles } from "@/components/AtFiles";
import { WriteBox } from "@/components/WriteBox";
import { useUnderstood } from "@/stores/understood";
import { BranchPicker, NewBranchFields } from "./BranchPicker";

/** Where the user says what to build. All of it is one box: the branch and the files above the words, and what can be done below. */
export function RequestBox({
  project,
  text,
  onChange,
  readOnly,
  inputRef,
  children,
}: {
  project: Project;
  text: string;
  onChange: (text: string) => void;
  /** While the request is being sized. */
  readOnly: boolean;
  inputRef?: Ref<HTMLTextAreaElement>;
  children: ReactNode;
}) {
  const id = useId();
  // What was understood stands below the words, so they take only the room they need.
  const isUnderstood = useUnderstood((s) => text !== "" && s.known[project.id]?.request === text);
  const all = useRef<HTMLDivElement>(null);
  const to = { kind: "project", id: project.id } as const;
  const { add, paste, isOver } = useAttachments(to, readOnly);
  const { write, list } = useAtFiles({ projects: [{ id: project.id, name: "" }], text, onChange, around: all, label: "Files of the project" });
  return (
    <section className="flex min-w-0 flex-col gap-2" aria-labelledby={id}>
      <h2 id={id} className="flex min-h-8 items-center text-base font-bold">
        What do you want to build or change?
      </h2>
      <div ref={all} className="askbox">
        {/* Above the words: Tab goes from the box to what sends them. */}
        <div className="flex min-w-0 flex-wrap items-center gap-2 border-b border-line p-1">
          {!readOnly && <BranchPicker project={project} request={text} />}
          <AttachButton busy={readOnly} add={add} isOver={isOver} />
          {!readOnly && <NewBranchFields project={project} request={text} />}
        </div>
        <WriteBox
          inputRef={inputRef}
          rows={isUnderstood ? 1 : 4}
          className="bare"
          value={text}
          readOnly={readOnly}
          onChange={write}
          onPaste={paste}
          aria-labelledby={id}
          placeholder="Send customers a reminder three days before an invoice is due"
        >
          <div className="flex min-w-0 flex-col gap-2 px-3 pb-2 empty:hidden">
            {!readOnly && list}
            <Attachments to={to} busy={readOnly} add={add} />
            <div className="flex min-w-0 flex-wrap items-center gap-2 empty:hidden">{children}</div>
          </div>
        </WriteBox>
      </div>
    </section>
  );
}
