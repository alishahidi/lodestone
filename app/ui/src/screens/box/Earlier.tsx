import { Button } from "@/components/Button";
import { Icon } from "@/components/Icon";
import { Menu } from "@/components/Menu";
import { ownWords } from "@/lib/request";
import { titleOf } from "@/lib/walks";
import { useRecentWalks } from "@/queries/box";

const MOST = 12;

/** What the user wrote before, to write it again. It comes into the box and does not start. */
export function Earlier({ workspaceId, onChoose }: { workspaceId: string; onChoose: (words: string) => void }) {
  const walks = useRecentWalks(workspaceId).data ?? [];
  const words = [...new Set(walks.map((v) => ownWords(v.walk.request).trim()))].slice(0, MOST);
  if (words.length === 0) return null;
  return (
    <Menu
      label="Earlier prompts"
      align="start"
      items={words.map((w) => ({ label: titleOf(w), onSelect: () => onChoose(w) }))}
      trigger={<Button variant="quiet" iconOnly aria-label="Earlier prompts" title="What you wrote before. It comes into the box."><Icon name="clock" /></Button>}
    />
  );
}
