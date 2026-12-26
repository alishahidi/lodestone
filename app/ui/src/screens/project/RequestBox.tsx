import { useId, useRef, type ReactNode, type Ref } from "react";
import type { Project } from "@/bindings";
import { AttachButton, Attachments, useAttachments } from "@/components/Attachments";
import { useAtFiles } from "@/components/AtFiles";
import { WriteBox } from "@/components/WriteBox";
import { useUnderstood } from "@/stores/understood";
import { useSlash } from "../box/useSlash";
import { BranchPicker, NewBranchFields } from "./BranchPicker";

/** Where the user says what to build. All of it is one box: the branch and the files above the words, and what can be done below. */
export function RequestBox({
  project,
  text,
  onChange,
  readOnly,
  inputRef,
  title = "What do you want to build or change?",
  lead,
  tools,
  chips,
  children,
}: {
  project: Project;
  text: string;
  onChange: (text: string) => void;
  /** While the request is being sized. */
  readOnly: boolean;
  inputRef?: Ref<HTMLTextAreaElement>;
  title?: string;
  /** Stands first above the words, such as the choice of the project. */
  lead?: ReactNode;
  /** Stands last above the words. */
  tools?: ReactNode;
  /** What was found for the words, right below them. */
  chips?: ReactNode;
  children: ReactNode;
}) {
  const id = useId();
  // What was understood stands below the words, so they take only the room they need.
  const isUnderstood = useUnderstood((s) => text !== "" && s.known[project.id]?.request === text);
  const all = useRef<HTMLDivElement>(null);
  const to = { kind: "project", id: project.id } as const;
  const { add, paste, isOver } = useAttachments(to, readOnly);
  const slash = useSlash({ workspaceId: project.workspace_id, text, onChange, around: all });
  const files = useAtFiles({ projects: [{ id: project.id, name: "" }], text, onChange, around: all, label: "Files of the project" });
  return (
    <section className="flex min-w-0 flex-col gap-2" aria-labelledby={id}>
      <h2 id={id} className="flex min-h-8 items-center text-base font-bold">
        {title}
      </h2>
      <div ref={all} className="askbox">
        {/* Above the words: Tab goes from the box to what sends them. */}
        <div className="flex min-w-0 flex-wrap items-center gap-2 border-b border-line p-1">
          {!readOnly && lead}
          {!readOnly && <BranchPicker project={project} request={text} />}
          <AttachButton busy={readOnly} add={add} isOver={isOver} />
          {!readOnly && tools}
          {!readOnly && <NewBranchFields project={project} request={text} />}
        </div>
        <WriteBox
          inputRef={inputRef}
          rows={isUnderstood ? 1 : 4}
          className="bare"
          value={text}
          readOnly={readOnly}
          onChange={(words) => (slash.write(words), files.write(words))}
          onPaste={paste}
          aria-labelledby={id}
          placeholder="Send customers a reminder three days before an invoice is due"
        >
          <div className="flex min-w-0 flex-col gap-2 px-3 pb-2 empty:hidden">
            {!readOnly && files.list}
            {!readOnly && slash.list}
            {!readOnly && chips}
            <Attachments to={to} busy={readOnly} add={add} />
            <div className="flex min-w-0 flex-wrap items-center gap-2 empty:hidden">{children}</div>
          </div>
        </WriteBox>
      </div>
    </section>
  );
}
