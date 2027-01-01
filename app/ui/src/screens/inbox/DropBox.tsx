import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { useRef } from "react";
import { toast } from "sonner";
import { Button } from "@/components/Button";
import { Field } from "@/components/Field";
import { SendKey, WriteBox } from "@/components/WriteBox";
import { Icon } from "@/components/Icon";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/errors";
import { markPlace } from "@/lib/markPage";
import { folderName, shortPath } from "@/lib/path";
import { useDroppedPaths } from "@/lib/useDroppedPaths";
import { useHealth, useHomeDir } from "@/queries/hooks";
import { useAddToInbox, useIsAdding } from "@/queries/inbox";
import { useInboxStore, useNewDrop } from "@/stores/inbox";

/** What is chosen, each with the way to leave it out again. */
function Chosen({ paths, busy, onRemove }: { paths: string[]; busy: boolean; onRemove: (path: string) => void }) {
  const home = useHomeDir();
  if (paths.length === 0) return null;
  return (
    <ul aria-label="Files to read">
      {paths.map((path) => (
        <li key={path} className="li">
          <Icon name="file" />
          <span className="min-w-0 flex-1" title={path}>
            <span dir="auto" className="block truncate">{folderName(path)}</span>
            <span dir="auto" className="block truncate text-xs text-fg3">{shortPath(path, home)}</span>
          </span>
          <Button variant="quiet" iconOnly aria-label={`Leave out ${folderName(path)}`} title="Leave it out" busy={busy} onClick={() => onRemove(path)}>
            <Icon name="x" />
          </Button>
        </li>
      ))}
    </ul>
  );
}

/** Where files are dropped and text is pasted. Nobody reads anything before the user says so. */
export function DropBox({ workspaceId, onRead, onSetup }: {
  workspaceId: string;
  /** It is in the Inbox now, and Claude Code reads it. */
  onRead: (dropId: string) => void;
  /** It is a folder with rules and so on, which the library imports. */
  onSetup: (address: string) => void;
}) {
  const { text, paths } = useNewDrop(workspaceId);
  const write = useInboxStore((s) => s.write);
  const add = useAddToInbox(workspaceId);
  const isAdding = useIsAdding(workspaceId);
  const claudeMissing = useHealth().data?.claude.found === false;
  const box = useRef<HTMLTextAreaElement>(null);

  const change = (next: Partial<{ text: string; paths: string[] }>) => {
    if (add.isError) add.reset();
    write(workspaceId, next);
  };
  const addPaths = (more: string[]) => {
    if (isAdding) {
      toast.warning("Lodestone still adds what you dropped before. Drop this again in a moment.");
      return;
    }
    // From the newest list: a dialog can be open for a long time.
    const now = useInboxStore.getState().drafts[workspaceId]?.paths ?? [];
    change({ paths: [...new Set([...now, ...more])] });
  };
  const isOver = useDroppedPaths(addPaths);
  const choose = async (directory: boolean) => {
    try {
      const picked = await openDialog({ directory, multiple: !directory, title: directory ? "Choose a folder" : "Choose files" });
      if (picked) addPaths([picked].flat());
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };
  const canRead = !claudeMissing && (text.trim() !== "" || paths.length > 0);
  const start = () => {
    const isStill = markPlace();
    add.mutate(
      { text, paths },
      {
        onSuccess: (added) => {
          // Who left finds it in the Inbox, and a folder with a setup still in this box.
          if (!isStill()) return;
          if (added.kind === "setup") {
            write(workspaceId, { paths: [] });
            return onSetup(added.address);
          }
          onRead(added.drop_id);
        },
      },
    );
  };

  return (
    <section aria-label="Something new" className={cn("drop flex min-w-0 flex-col gap-2 p-3", isOver && "over")}>
      <p className="flex min-w-0 items-center gap-2">
        <Icon name="upload" />
        <span className="min-w-0 flex-1">Drop files, a chat export or a folder here</span>
      </p>
      <Chosen
        paths={paths}
        busy={isAdding}
        onRemove={(path) => {
          change({ paths: paths.filter((p) => p !== path) });
          box.current?.focus();
        }}
      />
      <Field label="Or paste text">
        {({ id, describedBy }) => (
          <WriteBox
            inputRef={box}
            id={id}
            rows={3}
            aria-describedby={describedBy}
            error={add.error ? errorMessage(add.error) : null}
            value={text}
            readOnly={isAdding}
            onChange={(words) => change({ text: words })}
            onSend={() => canRead && !isAdding && start()}
            placeholder="Meeting notes, a chat, a list of complaints"
          />
        )}
      </Field>
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        <Button iconOnly aria-label="Add files" title="Add files" disabled={isAdding} onClick={() => void choose(false)}>
          <Icon name="file" />
        </Button>
        <Button iconOnly aria-label="Import a folder" title="Import a folder" disabled={isAdding} onClick={() => void choose(true)}>
          <Icon name="folder" />
        </Button>
        <span className="ml-auto flex items-center gap-2">
          <SendKey />
          <Button
            variant="primary"
            busy={isAdding}
            aria-disabled={!canRead}
            title={claudeMissing ? "Claude Code is not found" : undefined}
            onClick={() => canRead && start()}
          >
            {isAdding ? "Adding" : "Read and propose"}
          </Button>
        </span>
      </div>
      <p className="text-xs text-fg3">
        Read without any tools. Secrets that are recognised are taken out first. Nothing changes before you accept it.
      </p>
    </section>
  );
}
