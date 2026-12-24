import { useEffect, useState } from "react";
import { commands, events, type AtWork } from "@/bindings";
import { Button, DecideButton } from "@/components/Button";
import { Dialog } from "@/components/Dialog";
import { errorMessage } from "@/lib/errors";
import { useCloseAnswer, useCloseWork } from "@/queries/closing";

/** What the question says, by how far it is. */
function words({ count, what }: AtWork, stopping: boolean) {
  if (stopping) return { title: "Closing Lodestone", text: "Everything is being stopped. The window closes by itself after that." };
  if (count === 0) return { title: "Everything is finished", text: "Nothing is being worked on any more. Close Lodestone, or stay open?" };
  return { title: "Close Lodestone?", text: `${what} Stop ${count === 1 ? "it" : "them"}, or stay open?` };
}

function Question({ asked, first, onStay }: { asked: number; first: AtWork; onStay: () => void }) {
  const atWork = useCloseWork(asked, first).data;
  const answer = useCloseAnswer();
  const { reset } = answer;
  // Without this, the desktop asks beside the window. Each time, because the window could hang by now.
  useEffect(() => {
    reset();
    void commands.closeShown();
  }, [asked, reset]);
  const stopping = answer.variables === "stop" && !answer.isError;
  const busy = stopping || answer.isPending;
  const { title, text } = words(atWork, stopping);
  return (
    <Dialog
      open
      busy={busy}
      onOpenChange={onStay}
      title={title}
      description={<span role="status">{text}</span>}
      footer={
        <>
          <Button aria-disabled={busy} onClick={() => !busy && onStay()}>
            Stay open
          </Button>
          <DecideButton variant="danger" busy={busy} onDecide={() => answer.mutate(atWork.count === 0 ? "close" : "stop")}>
            {atWork.count === 0 && !stopping ? "Close" : "Stop and close"}
          </DecideButton>
        </>
      }
    >
      {atWork.count > 0 && !stopping && <p className="text-fg2">Tasks keep what they did so far, and can be started again later.</p>}
      {answer.isError && (
        <p role="alert" className="text-failed">
          {errorMessage(answer.error)}
        </p>
      )}
    </Dialog>
  );
}

/** Asks before the window closes while something runs. Used once, by the whole app. */
export function CloseQuestion() {
  const [question, setQuestion] = useState({ asked: 0, first: null as AtWork | null });
  useEffect(() => {
    const listening = events.closeAsked.listen(({ payload }) => setQuestion(({ asked }) => ({ asked: asked + 1, first: payload.at_work })));
    return () => void listening.then((end) => end());
  }, []);
  const { asked, first } = question;
  return first && <Question asked={asked} first={first} onStay={() => setQuestion({ asked, first: null })} />;
}
