import { useNavigate } from "react-router";
import type { LibraryItem } from "@/bindings";
import { Button } from "@/components/Button";
import { Field } from "@/components/Field";
import { SendKey, WriteBox } from "@/components/WriteBox";
import { errorMessage } from "@/lib/errors";
import { useHealth } from "@/queries/hooks";
import { useWish } from "@/queries/inbox";
import { useInboxStore } from "@/stores/inbox";

/** Changes the library in the user's own words. It opens the proposals, and nothing is saved before the user accepts one. */
export function Wish({ workspaceId, item }: { workspaceId: string; item: LibraryItem | null }) {
  const text = useInboxStore((s) => s.wishes[workspaceId]) ?? "";
  const write = useInboxStore((s) => s.setWish);
  const wish = useWish(workspaceId);
  const navigate = useNavigate();
  const claudeMissing = useHealth().data?.claude.found === false;
  const canSend = !claudeMissing && text.trim() !== "" && !wish.isPending;
  const send = () => {
    if (!canSend) return;
    wish.mutate({ text, itemId: item?.id ?? null }, { onSuccess: ({ dropped }) => void navigate(`/w/${workspaceId}/inbox/${dropped.id}`) });
  };
  return (
    <section aria-label="Change it in your own words" className="flex min-w-0 flex-wrap items-end gap-2">
      <div className="min-w-0 flex-1 basis-80 wrap-anywhere">
        <Field
          label="Tell Lodestone what to change"
          hint={`Claude Code shows you the change first. Nothing is saved before you accept it.${item ? ` "This" means ${item.name}.` : ""}`}
        >
          {({ id, describedBy }) => (
            <WriteBox
              id={id}
              aria-describedby={describedBy}
              rows={2}
              value={text}
              readOnly={wish.isPending}
              error={wish.error ? errorMessage(wish.error) : null}
              onChange={(words) => {
                if (wish.isError) wish.reset();
                write(workspaceId, words);
              }}
              onSend={send}
              placeholder="Make this rule shorter. Add a rule about tests."
            />
          )}
        </Field>
      </div>
      <span className="flex min-w-0 flex-wrap items-center gap-2">
        <SendKey />
        <Button busy={wish.isPending} aria-disabled={!canSend} title={claudeMissing ? "Claude Code is not found" : undefined} onClick={send}>
          Show me the change
        </Button>
      </span>
    </section>
  );
}
