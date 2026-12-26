import { useState, type ReactNode } from "react";
import { Button } from "@/components/Button";
import { CopyButton } from "@/components/CopyButton";
import { Dialog } from "@/components/Dialog";
import { asName, reportAddress, reportFacts, withArticle } from "@/lib/about";
import { shortPath } from "@/lib/path";
import { readStored, writeStored } from "@/lib/storage";
import { useAbout, useHealth, useHomeDir } from "@/queries/hooks";
import { openLink } from "@/queries/links";

/** Remembers that the notice about an early version was seen. */
export const SEEN_KEY = "lodestone.earlySeen";

const parts = [
  { name: "Works now", text: "Linux, with Claude Code." },
  { name: "Not yet", text: "Windows, macOS and other AIs." },
  { name: "Before you start", text: "Commit your work or back it up. Mistakes in Lodestone could damage files of your projects." },
];

/**
 * The quiet sign beside the logo that this version is not final, and what that means. It opens by itself at the first start.
 * A final version has neither. `children` wait until the notice is closed, so that two dialogs never open together.
 */
export function Early({ children }: { children?: ReactNode }) {
  const about = useAbout().data;
  const claude = useHealth().data?.claude.version;
  const home = useHomeDir();
  const [isSeen, setSeen] = useState(() => readStored(SEEN_KEY) === "1");
  const [isAsked, setAsked] = useState(false);
  if (!about) return null;
  if (!about.stage) return children;
  const { stage } = about;
  const isOpen = isAsked || !isSeen;
  const facts = reportFacts(about, claude);

  function change(open: boolean) {
    setAsked(open);
    if (open || isSeen) return;
    writeStored(SEEN_KEY, "1");
    setSeen(true);
  }

  return (
    <>
      <button type="button" className="early" onClick={() => change(true)} aria-label={`${asName(stage)}, about this version`} title={`About this ${stage}`}>
        {asName(stage)}
      </button>
      <Dialog
        careful
        open={isOpen}
        onOpenChange={change}
        title={`About this ${stage}`}
        description={`This is ${withArticle(stage)}: an early version for people who want to try Lodestone. Things can break, and can change from one version to the next.`}
        footer={
          <>
            <Button onClick={() => void openLink(reportAddress(facts))}>Report a problem</Button>
            <Button variant="primary" onClick={() => change(false)}>
              {isSeen ? "Close" : "Got it"}
            </Button>
          </>
        }
      >
        <dl className="grid grid-cols-[max-content_minmax(0,1fr)] gap-x-4 gap-y-2">
          {parts.map(({ name, text }) => (
            <div key={name} className="contents">
              <dt className="text-fg3">{name}</dt>
              <dd>{text}</dd>
            </div>
          ))}
          <div className="contents">
            <dt className="text-fg3">Your data</dt>
            <dd className="flex min-w-0 items-start gap-2">
              <span className="min-w-0 flex-1">
                The database, logs and backups are in <span className="path wrap-anywhere">{shortPath(about.data_dir, home)}</span>
              </span>
              <CopyButton text={about.data_dir} what="data folder path" iconOnly />
            </dd>
          </div>
        </dl>
        <div className="border-t border-line pt-3">
          <p>"Report a problem" opens a form on GitHub in your browser, with this filled in. You can change it there. Lodestone itself sends nothing about you. It asks GitHub for a newer version only if you allow it.</p>
          <dl className="mt-2 grid grid-cols-[max-content_minmax(0,1fr)] gap-x-4 gap-y-1 text-xs">
            {facts.map(({ id, name, value }) => (
              <div key={id} className="contents">
                <dt className="text-fg3">{name}</dt>
                <dd>{value}</dd>
              </div>
            ))}
          </dl>
        </div>
      </Dialog>
      {!isOpen && children}
    </>
  );
}
