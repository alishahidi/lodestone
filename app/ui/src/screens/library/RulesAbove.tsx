import { useState } from "react";
import { useNavigate } from "react-router";
import type { Project } from "@/bindings";
import { Button } from "@/components/Button";
import { Section } from "@/components/Section";
import { shortPath } from "@/lib/path";
import { readStoredList, writeStored } from "@/lib/storage";
import { useHomeDir, useProjects } from "@/queries/hooks";
import { useLibrarySources, useRulesAbove, type Place } from "@/queries/sources";
import { countsOf } from "./kinds";

const LATER_KEY = "lodestone.rulesAboveLater";

/** Offers the rules of the folder above a project, until the library has them or the user does not want them. */
export function OfferRulesAbove({ project }: { project: Project }) {
  const above = useRulesAbove(project.workspace_id).data?.find((a) => a.project_ids.includes(project.id));
  const sources = useLibrarySources(project.workspace_id).data;
  const home = useHomeDir();
  const navigate = useNavigate();
  const [later, setLater] = useState(() => readStoredList(LATER_KEY));
  // The same folder can matter in another workspace, which has a library of its own.
  const key = `${project.workspace_id} ${above?.folder}`;
  if (!above || !sources || later.includes(key) || sources.some((s) => s.kind === "folder" && s.address === above.folder)) return null;
  const notNow = () => {
    const next = [...later, key];
    writeStored(LATER_KEY, JSON.stringify(next));
    setLater(next);
    document.getElementById("main")?.focus();
  };
  return (
    <section className="band" aria-label="Rules above this project">
      <span className="min-w-0 flex-[1_1_240px] wrap-anywhere">
        {`The folder above this project, ${shortPath(above.folder, home)}, has ${countsOf(above.kinds)}. Your library can take them. You see each one first.`}
      </span>
      <span className="flex gap-2">
        <Button onClick={() => void navigate(`/w/${project.workspace_id}/library/packs`, { state: { address: above.folder } })}>Look at them</Button>
        <Button variant="quiet" title="You find them later in Library, Packs" onClick={notNow}>Not now</Button>
      </span>
    </section>
  );
}

/** Every folder with rules above a project, to look at them and take them now or again. */
export function FoldersAbove({ workspaceId, busy, onLook }: { workspaceId: string; busy: boolean; onLook: (place: Pick<Place, "kind" | "address">) => void }) {
  const above = useRulesAbove(workspaceId).data ?? [];
  const sources = useLibrarySources(workspaceId).data ?? [];
  const names = new Map(useProjects(workspaceId).data?.map(({ project }) => [project.id, project.name]));
  const home = useHomeDir();
  if (above.length === 0) return null;
  return (
    <Section title="Rules in folders above your projects">
      <ul>
        {above.map(({ folder, kinds, project_ids }) => {
          const isTaken = sources.some((s) => s.kind === "folder" && s.address === folder);
          const about = [countsOf(kinds), `above ${project_ids.map((id) => names.get(id) ?? "a project").join(", ")}`, ...(isTaken ? ["in your library, see Installed packs"] : [])].join(", ");
          return (
            <li key={folder} className="li flex-wrap">
              <div className="min-w-0 flex-1 basis-40">
                <p dir="auto" className="truncate" title={folder}>{shortPath(folder, home)}</p>
                <p dir="auto" className="truncate text-xs text-fg3" title={about}>{about}</p>
              </div>
              <Button aria-label={`${isTaken ? "Update from" : "Look at the rules in"} ${folder}`} busy={busy} onClick={() => onLook({ kind: "folder", address: folder })}>
                {isTaken ? "Update" : "Look at them"}
              </Button>
            </li>
          );
        })}
      </ul>
    </Section>
  );
}
