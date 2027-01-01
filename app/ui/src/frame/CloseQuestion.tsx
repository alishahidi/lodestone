import { useEffect, useState } from "react";
import { commands, events, type AtWork } from "@/bindings";
import { Button, DecideButton } from "@/components/Button";
import { Dialog } from "@/components/Dialog";
import { errorMessage } from "@/lib/errors";
import { useCloseAnswer, useCloseWork } from "@/queries/closing";
import { followHeld, heldPlaces, useHeld } from "@/stores/held";

/** What the question says, by how far it is. `held` is where something was typed that would be lost. */
function words({ count, what }: AtWork, stopping: boolean, held: string) {
  if (stopping) return { title: "Closing Lodestone", text: "Everything is being stopped. The window closes by itself after that." };
  if (count === 0 && held) return { title: "Close and lose what you typed?", text: `What you typed in ${held} is not sent or saved.` };
  if (count === 0) return { title: "Everything is finished", text: "Nothing is being worked on any more. Close Lodestone, or stay open?" };
  return { title: "Close Lodestone?", text: `${what} Stop ${count === 1 ? "it" : "them"}, or stay open?` };
}

function Question({ asked, first, onStay }: { asked: number; first: AtWork; onStay: () => void }) {
  const atWork = useCloseWork(asked, first).data;
  const answer = useCloseAnswer();
  const held = useHeld();
  const { reset } = answer;
  // Without this, the desktop asks beside the window. Each time, because the window could hang by now.
  useEffect(() => {
    reset();
    void commands.closeShown();
  }, [asked, reset]);
  const stopping = answer.variables === "stop" && !answer.isError;
  const busy = stopping || answer.isPending;
  const { title, text } = words(atWork, stopping, held);
  const close = held ? "Close and lose it" : "Close";
  return (
    <Dialog
      open
      busy={busy}
      onOpenChange={onStay}
      title={title}
      description={<span role="status">{text}</span>}
      footer={
        <>
          <Button busy={busy} onClick={onStay}>
            {held && atWork.count === 0 ? "Stay" : "Stay open"}
          </Button>
          <DecideButton variant="danger" busy={busy} onDecide={() => answer.mutate(atWork.count === 0 ? "close" : "stop")}>
            {atWork.count === 0 && !stopping ? close : "Stop and close"}
          </DecideButton>
        </>
      }
    >
      {atWork.count > 0 && !stopping && <p className="text-fg2">Tasks keep what they did so far, and can be started again later.</p>}
      {held && !stopping && (
        <p className="text-fg2">
          {atWork.count > 0 && `What you typed in ${held} is not sent or saved, and is lost when you close. `}
          Lodestone never writes it to the disk, because it can hold a secret.
        </p>
      )}
      {answer.isError && (
        <p role="alert" className="text-failed">
          {errorMessage(answer.error)}
        </p>
      )}
    </Dialog>
  );
}

/** Tells the backend whether words would be lost, when that changes. Only it can hold the window back. */
function tellHeld() {
  let told = false;
  const tell = () => {
    const holds = heldPlaces().length > 0;
    if (holds === told) return;
    told = holds;
    // When this cannot be said, nothing is asked. That is no reason to disturb somebody who types.
    commands.closeHolds(holds).catch(() => (told = !holds));
  };
  tell();
  return followHeld(tell);
}

/** Asks before the window closes while something runs, or while words would be lost. Used once, by the whole app. */
export function CloseQuestion() {
  const [question, setQuestion] = useState({ asked: 0, first: null as AtWork | null });
  useEffect(() => {
    const listening = events.closeAsked.listen(({ payload }) => setQuestion(({ asked }) => ({ asked: asked + 1, first: payload.at_work })));
    return () => void listening.then((end) => end());
  }, []);
  useEffect(tellHeld, []);
  const { asked, first } = question;
  return first && <Question asked={asked} first={first} onStay={() => setQuestion({ asked, first: null })} />;
}
