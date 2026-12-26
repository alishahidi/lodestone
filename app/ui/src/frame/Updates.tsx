import { useState } from "react";
import { toast } from "sonner";
import type { Release, Updates } from "@/bindings";
import { Button } from "@/components/Button";
import { CopyButton } from "@/components/CopyButton";
import { Dialog } from "@/components/Dialog";
import { Icon } from "@/components/Icon";
import { Markdown } from "@/components/Markdown";
import { errorMessage } from "@/lib/errors";
import { useAbout } from "@/queries/hooks";
import { openLink } from "@/queries/links";
import { useSetUpdates, useSkipVersion, useUpdates } from "@/queries/updates";

/** How this Lodestone is updated. The user does it: Lodestone installs nothing. */
function HowTo({ command }: { command: Updates["command"] }) {
  if (!command) return <p className="text-fg2">This Lodestone was built from source. Take the new version from the repository and build it again.</p>;
  return (
    <div className="flex min-w-0 flex-col gap-2">
      <h3 className="font-bold">To update, run this in a terminal</h3>
      <div className="flex min-w-0 items-center gap-2 rounded border border-line bg-sunk py-1 pl-3">
        {/* Whole, and not cut: a person reads a command before running it. */}
        <code dir="ltr" className="min-w-0 flex-1 wrap-anywhere">{command}</code>
        <CopyButton variant="quiet" text={command} what="update command" />
      </div>
      <p className="text-fg2">Then close Lodestone and open it again.</p>
    </div>
  );
}

/** What is new in a release, and how to get it. */
export function UpdateDialog({ release, updates, open, onOpenChange }: { release: Release; updates: Updates; open: boolean; onOpenChange: (open: boolean) => void }) {
  const have = useAbout().data?.version;
  const skip = useSkipVersion();
  return (
    <Dialog
      careful
      open={open}
      onOpenChange={onOpenChange}
      busy={skip.isPending}
      title={`Lodestone ${release.version} is available`}
      description={have && `You have ${have}.`}
      footer={
        <>
          {!updates.skipped && (
            <Button busy={skip.isPending} onClick={() => skip.mutate(release.version, { onSuccess: () => onOpenChange(false) })}>
              Skip this version
            </Button>
          )}
          <Button onClick={() => void openLink(release.page)}>Open release page</Button>
          <Button variant="primary" onClick={() => onOpenChange(false)}>
            Close
          </Button>
        </>
      }
    >
      {release.notes.trim() && (
        <div className="flex min-w-0 flex-col gap-2">
          <h3 className="font-bold">What is new</h3>
          {/* The keyboard can scroll it. */}
          <div role="region" aria-label="What is new" tabIndex={0} className="scroll max-h-[clamp(6rem,100vh-31rem,16rem)] rounded border border-line px-3 py-2">
            <Markdown text={release.notes} />
          </div>
        </div>
      )}
      <HowTo command={updates.command} />
    </Dialog>
  );
}

/** The quiet line in the sidebar when there is a newer version. Nothing opens by itself. */
export function UpdateLine() {
  const updates = useUpdates().data;
  const [isOpen, setOpen] = useState(false);
  if (!updates?.release || updates.skipped) return null;
  return (
    <>
      <button type="button" className="nav text-fg!" title={`Lodestone ${updates.release.version} is available`} onClick={() => setOpen(true)}>
        <Icon name="download" />
        Update available
      </button>
      <UpdateDialog release={updates.release} updates={updates} open={isOpen} onOpenChange={setOpen} />
    </>
  );
}

/** Asks once whether Lodestone may look for updates. Until there is a yes, it does not. */
export function MayLookForUpdates() {
  const updates = useUpdates().data;
  const set = useSetUpdates();
  const [isAnswered, setAnswered] = useState(false);
  if (!updates) return null;

  function answer(on: boolean) {
    setAnswered(true);
    set.mutate(on, { onError: (e) => void toast.error(`Your answer was not kept. ${errorMessage(e)}`) });
  }

  return (
    <Dialog
      careful
      open={updates.on == null && !isAnswered}
      onOpenChange={() => answer(false)}
      title="Should Lodestone look for updates?"
      description="Once a day it asks GitHub for the newest version, and a line in the sidebar tells you when there is one. It never downloads or installs anything by itself."
      footer={
        <>
          <Button onClick={() => answer(false)}>No, thanks</Button>
          <Button variant="primary" onClick={() => answer(true)}>
            Yes, once a day
          </Button>
        </>
      }
    >
      <p className="text-fg2">Nothing about you or your projects is sent. GitHub sees your IP address, as with every page that you open there. You can change this in Settings.</p>
    </Dialog>
  );
}
