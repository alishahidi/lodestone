import { useRef } from "react";
import { useLocation, useMatch, useNavigate } from "react-router";
import { Button } from "@/components/Button";
import { Icon } from "@/components/Icon";
import { WriteBox } from "@/components/WriteBox";
import { nameOf } from "@/lib/fileTree";
import { homeKey, useBox } from "@/stores/box";
import { useCode } from "@/stores/code";
import { usePlanning } from "@/stores/planning";
import { places, sections } from "./sections";
import { useChosenProject } from "./useChosenProject";

/** Pages that have a box of their own, or nothing to ask about. */
const without = /^\/(w\/[^/]+$|w\/[^/]+\/changes\/|w\/[^/]+\/library$|p\/[^/]+(\/(overview|plan|request\/.+))?$|setup|settings|workspaces|debug)/;

/** Where the words of the box on a place are kept until they are sent. */
export const slimKey = (workspaceId: string) => `slim-${workspaceId}`;

/** One line to write in, below every place. It begins a talk that knows which place the user looked at. */
export function SlimBox({ workspaceId }: { workspaceId: string }) {
  const { pathname } = useLocation();
  const navigate = useNavigate();
  const inPlace = useMatch("/w/:ws/:place/*")?.params.place;
  const { project, tab } = useChosenProject(workspaceId);
  const key = slimKey(workspaceId);
  const text = usePlanning((s) => s.texts[key] ?? "");
  const setText = usePlanning((s) => s.setText);
  const file = useCode((s) => (tab === "code" && project ? s.looking[project.id] : undefined));
  const box = useRef<HTMLTextAreaElement>(null);
  if (without.test(pathname) || !project) return null;
  const place = tab ? (places.find((p) => p.tab === tab)?.label ?? tab) : sections.find((s) => s.path(workspaceId).endsWith(`/${inPlace}`))?.label;
  const send = () => {
    const words = text.trim();
    if (!words) return box.current?.focus();
    const { texts } = usePlanning.getState();
    // Words that wait on the first page are kept, and these stand below them.
    const there = texts[homeKey(workspaceId)]?.trim();
    setText(homeKey(workspaceId), there ? `${there}\n\n${words}` : words);
    setText(key, "");
    if (place) useBox.getState().setAbout(project.id, { label: file ? `${nameOf(file)} of ${project.name}` : `${place}${tab ? ` of ${project.name}` : ""}`, text: `The user wrote this while looking at the page "${place}"${tab ? ` of the project ${project.name}` : ""} in Lodestone.${file ? ` The file ${file} was open.` : ""}` });
    void navigate(`/w/${workspaceId}`, { state: { write: true, project: tab ? project.id : undefined, sendNow: there ? undefined : words } });
  };
  const asks = file ? `Ask about ${nameOf(file)}, or say what to change` : "Ask, or say what to change here";
  return (
    <form className="slimbox" onSubmit={(e) => (e.preventDefault(), send())}>
      <WriteBox inputRef={box} rows={1} enterSends value={text} onSend={send} onChange={(words) => setText(key, words)} aria-label={asks} placeholder={asks} />
      <Button type="submit" variant="primary" aria-disabled={!text.trim()} title="Enter sends, Shift+Enter begins a new line"><Icon name="send" />Send</Button>
    </form>
  );
}
