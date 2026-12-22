import { useId, type ReactNode, type Ref } from "react";
import { Textarea } from "@/components/Field";

/** Where the user says what to build, with a row of notes and buttons below. */
export function RequestBox({
  text,
  onChange,
  readOnly,
  inputRef,
  children,
}: {
  text: string;
  onChange: (text: string) => void;
  /** While the request is being sized. */
  readOnly: boolean;
  inputRef?: Ref<HTMLTextAreaElement>;
  children: ReactNode;
}) {
  const id = useId();
  return (
    <section className="flex min-w-0 flex-col gap-2" aria-labelledby={id}>
      <h2 id={id} className="text-base font-bold">
        What do you want to build or change?
      </h2>
      <Textarea
        ref={inputRef}
        rows={4}
        value={text}
        readOnly={readOnly}
        onChange={(e) => onChange(e.target.value)}
        aria-labelledby={id}
        placeholder="Send customers a reminder three days before an invoice is due"
      />
      <div className="flex min-w-0 flex-wrap items-center gap-2 empty:hidden">{children}</div>
    </section>
  );
}
