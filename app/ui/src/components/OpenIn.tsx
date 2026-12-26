import type { FolderOf, OpenWith } from "@/bindings";
import { Button } from "@/components/Button";
import { Icon } from "@/components/Icon";
import { Menu } from "@/components/Menu";
import { errorMessage } from "@/lib/errors";
import { useOpenFolder } from "@/queries/byHand";

/** The user's own programs that can open a folder. */
export const programs: { with: OpenWith; label: string }[] = [
  { with: "editor", label: "In the editor" },
  { with: "terminal", label: "In a terminal" },
  { with: "files", label: "In the file manager" },
];

/** Opens the folder of a project or a task in one of the user's own programs. */
export function OpenIn({ of, name }: { of: FolderOf; name: string }) {
  const open = useOpenFolder();
  return (
    <>
    <Menu
      label={`Open the folder of ${name}`}
      trigger={
        <Button variant="quiet" aria-label={`Open the folder of ${name}`}>
          <Icon name="folder" />
          Open folder
        </Button>
      }
      items={programs.map((p) => ({
        label: p.label,
        onSelect: () => open.mutate({ of, with: p.with }),
      }))}
    />
    {open.isError && (
      <span role="alert" className="min-w-0 text-xs text-failed [overflow-wrap:anywhere]">
        {errorMessage(open.error)}
      </span>
    )}
    </>
  );
}
