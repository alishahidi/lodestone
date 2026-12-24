import { useId } from "react";
import type { ChangeSet } from "@/bindings";
import { Button } from "@/components/Button";
import { Markdown } from "@/components/Markdown";
import { Section } from "@/components/Section";
import { SendKey, WriteBox } from "@/components/WriteBox";
import { usePlanChange } from "@/queries/changes";
import { useChangeStore } from "@/stores/changes";

/** What was said about the plan, and a field to say more. Claude Code changes the plan then. */
export function TalkAboutPlan({ change }: { change: ChangeSet }) {
  const id = useId();
  const wish = useChangeStore((s) => s.wishes[change.id]) ?? "";
  const setWish = useChangeStore((s) => s.setWish);
  const plan = usePlanChange();
  const send = () => wish.trim() && !plan.isPending && plan.mutate({ changeId: change.id, wish });
  return (
    <Section title="Change this plan">
      <div className="flex min-w-0 flex-col gap-3 pt-3">
        {change.talk.length > 0 && (
          <ol aria-label="What was said about this plan" className="flex min-w-0 flex-col gap-3">
            {change.talk.map((said, i) => (
              <li key={i} className="flex min-w-0 flex-col gap-1 [overflow-wrap:anywhere]">
                <p dir="auto" className="rounded bg-sel p-2 whitespace-pre-wrap">
                  <span className="sr-only">You: </span>
                  {said.wish}
                </p>
                <div dir="auto" className="px-2 text-fg2">
                  <span className="sr-only">Claude Code: </span>
                  <Markdown text={said.answer || "The plan is changed."} />
                </div>
              </li>
            ))}
          </ol>
        )}
        <div className="flex min-w-0 flex-col gap-1">
          <label htmlFor={id} className="text-xs text-fg2">
            What should be different? You can also ask something.
          </label>
          <WriteBox id={id} rows={3} value={wish} onChange={(text) => setWish(change.id, text)} onSend={send} placeholder="Keep the old field for one more release, and say so in the contract." />
        </div>
        <div className="flex min-w-0 flex-wrap items-center justify-end gap-2">
          <SendKey />
          <Button disabled={!wish.trim()} why={wish.trim() ? undefined : "Write what should be different first"} onClick={send}>
            Send
          </Button>
        </div>
      </div>
    </Section>
  );
}
