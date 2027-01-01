import { useNavigate } from "react-router";
import type { Project } from "@/bindings";
import { homeKey } from "@/stores/box";
import { usePlanning } from "@/stores/planning";

/** Begins a talk with these words, as if they were typed on the first page. Words that wait there are kept, and then nothing is sent by itself. */
export function useBeginTalk({ id, workspace_id }: Project): (words: string) => void {
  const navigate = useNavigate();
  return (words) => {
    const key = homeKey(workspace_id);
    const { texts, setText } = usePlanning.getState();
    const there = texts[key]?.trim();
    setText(key, there ? `${there}\n\n${words}` : words);
    void navigate(`/w/${workspace_id}`, { state: { write: true, project: id, sendNow: there ? undefined : words } });
  };
}
