import type { Project } from "@/bindings";
import { Button } from "@/components/Button";
import { Icon } from "@/components/Icon";
import { Menu, type MenuItem } from "@/components/Menu";
import { layouts } from "@/lib/docs";
import { useProjects } from "@/queries/hooks";
import { useLibraryItems } from "@/queries/library";
import { useBox } from "@/stores/box";

/** Most skills and agents in the menu. `/` finds the others. */
const MOST = 12;

/** What can be added to a message by hand. Words go into the box, where they can be read and changed. */
export function Plus({ project, text, onChange }: { project: Project; text: string; onChange: (text: string) => void }) {
  const others = (useProjects(project.workspace_id).data ?? []).filter((p) => p.project.id !== project.id);
  const items = (useLibraryItems(project.workspace_id).data ?? []).filter((i) => i.enabled && ["skill", "agent", "command"].includes(i.body.kind));
  const pick = useBox((s) => s.pick);
  const add = (words: string) => onChange([text.trimEnd(), words].filter(Boolean).join(" "));
  const all: MenuItem[] = [
    ...others.map(({ project: p }): MenuItem => ({ label: `Read ${p.name} too`, icon: "folder", onSelect: () => pick(project.id, p.name, true) })),
    ...items.slice(0, MOST).map((i): MenuItem => ({ label: `Use ${i.name}`, note: `A ${i.body.kind} of your library`, icon: "library", onSelect: () => add(`/${i.name}`) })),
    ...layouts.map((l): MenuItem => ({ label: l.id === "empty" ? "Write a document" : `Write a document: ${l.name}`, note: l.id === "empty" ? undefined : l.what, icon: "file", onSelect: () => add(l.id === "empty" ? "and write a document about it" : `and write a document about it, with the layout ${l.name}`) })),
  ];
  return (
    <Menu
      label="Add to it"
      align="start"
      items={all}
      trigger={
        <Button variant="quiet" iconOnly aria-label="Add to it" title="Another project, a skill or a document">
          <Icon name="plus" />
        </Button>
      }
    />
  );
}
