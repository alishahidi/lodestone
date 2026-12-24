import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { toast } from "sonner";
import type { AttachedTo } from "@/bindings";
import { errorMessage } from "@/lib/errors";
import { formatBytes } from "@/lib/format";
import { useDroppedPaths } from "@/lib/useDroppedPaths";
import { useAttach, useAttached, useDetach } from "@/queries/attach";
import { Button } from "./Button";
import { Icon } from "./Icon";

/** The files of a request: chosen, dropped on the window, or pasted as a picture. `paste` goes to its box. */
export function useAttachments(to: AttachedTo, busy: boolean) {
  const add = useAttach(to);
  const paste = (e: React.ClipboardEvent) => {
    const pictures = [...e.clipboardData.files].filter((f) => f.type.startsWith("image/"));
    if (pictures.length === 0 || busy) return;
    e.preventDefault();
    pictures.forEach((picture) => add.mutate({ picture }));
  };
  const isOver = useDroppedPaths((paths) => !busy && add.mutate({ paths }));
  return { add, paste, isOver };
}

type Adding = Pick<ReturnType<typeof useAttachments>, "add" | "isOver">;

/** The button that attaches files. It stands above the box, so that the next key after the words leads to what sends them. */
export function AttachButton({ busy, add, isOver }: { busy: boolean } & Adding) {
  const choose = async () => {
    try {
      const picked = await openDialog({ multiple: true, title: "Choose files" });
      if (picked) add.mutate({ paths: [picked].flat() });
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };
  return (
    <Button
      variant="quiet"
      className="shrink-0"
      disabled={busy}
      aria-disabled={add.isPending}
      title="Files, or a picture that you paste into the box. You can also drop files on the window."
      onClick={() => !add.isPending && void choose()}
    >
      <Icon name="image" />
      {isOver ? "Let go to attach it" : "Attach"}
    </Button>
  );
}

/** The files that are attached. */
export function Attachments({ to, busy, add }: { to: AttachedTo; busy: boolean } & Pick<Adding, "add">) {
  const files = useAttached(to).data ?? [];
  const remove = useDetach(to);
  const error = add.error ?? remove.error;
  return (
    <div className="flex min-w-0 basis-full flex-col gap-1 empty:hidden">
      {files.length > 0 && (
        <ul aria-label="Attached files">
          {files.map((file) => (
            <li key={file.id} className="li">
              <Icon name={file.media_type?.startsWith("image/") ? "image" : "file"} />
              <span className="min-w-0 flex-1 truncate" title={file.name}>
                {file.name}
              </span>
              <span className="text-xs text-fg3">{formatBytes(file.bytes)}</span>
              <Button variant="quiet" iconOnly aria-label={`Take away ${file.name}`} title="Take it away" disabled={busy || remove.isPending} onClick={() => remove.mutate(file.id)}>
                <Icon name="x" />
              </Button>
            </li>
          ))}
        </ul>
      )}
      {(add.data?.notes ?? []).map((note) => (
        <p key={note} className="wrap-anywhere text-xs text-fg2">
          {note}
        </p>
      ))}
      {error && (
        <p role="alert" className="wrap-anywhere text-xs text-failed">
          It was not attached. {errorMessage(error)}
        </p>
      )}
    </div>
  );
}
