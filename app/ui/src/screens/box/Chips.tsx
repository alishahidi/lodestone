import type { Related } from "@/bindings";
import { Button } from "@/components/Button";
import { Icon } from "@/components/Icon";
import { useBox } from "@/stores/box";

/**
 * What was found for the words of the box, each with its reason. A project can be taken away or added with one click. Only a merge
 * reads other projects. For anything else Claude Code only gets their names, and the chip says so.
 */
export function Chips({ projectId, related, isMerge }: { projectId: string; related: Related | undefined; isMerge: boolean }) {
  const picked = useBox((s) => s.picked[projectId]);
  const pick = useBox((s) => s.pick);
  const about = useBox((s) => s.about[projectId]);
  const setAbout = useBox((s) => s.setAbout);
  const found = related?.others ?? [];
  // One that was added by hand stays, also when the words do not name it.
  const added = Object.keys(picked ?? {}).filter((name) => picked?.[name] && !found.some((o) => o.name === name));
  const projects = [
    ...found.map((o) => ({ name: o.name, isOn: picked?.[o.name] ?? o.is_on, why: o.why })),
    ...added.map((name) => ({ name, isOn: true, why: "You added it." })),
  ];
  const branches = (related?.branches ?? []).filter((b) => b.is_named && !b.is_here);
  const isEmpty = projects.length + branches.length + (related?.uses.length ?? 0) === 0 && !related?.document && !about;
  if (isEmpty) return null;
  return (
    <ul aria-label="Found for this" className="flex min-w-0 flex-wrap items-center gap-1">
      {about && (
        <li className="min-w-0">
          <Button className="max-w-full" title="Take it away" aria-label={`About ${about.label}. Take it away`} onClick={() => setAbout(projectId, undefined)}>
            <span dir="auto" className="truncate">{about.label}</span>
            <Icon name="x" />
          </Button>
        </li>
      )}
      {projects.map(({ name, isOn, why }) => (
        <li key={name} className="min-w-0">
          <Button
            variant={isOn ? "default" : "quiet"}
            className="max-w-full"
            aria-pressed={isOn}
            aria-label={`${isMerge ? "Read" : "Name"} ${name} too`}
            title={`${why} ${isMerge ? "The merge is compared with it." : "Claude Code gets its name, but not its files."} ${isOn ? "Click to leave it out." : "Click to use it."} The next request does the same.`}
            onClick={() => pick(projectId, name, !isOn)}
          >
            <Icon name={isOn ? "links" : "plus"} />
            <span className="truncate">{name}</span>
            {isOn && <span className="shrink-0 text-xs text-fg2">{isMerge ? " read too" : " named"}</span>}
          </Button>
        </li>
      ))}
      {branches.map((b) => (
        <li key={b.name} className="flex h-8 min-w-0 items-center gap-1 px-2 text-fg2" title={`The branch ${b.name}. You name it.`}>
          <Icon name="git" />
          <span dir="ltr" className="truncate">{b.name}</span>
        </li>
      ))}
      {(related?.uses ?? []).map((u) => (
        <li key={u.id} className="flex h-8 min-w-0 items-center gap-1 px-2 text-fg2" title={`The ${u.kind.replace("_", " ")} ${u.name} of your library. You name it.`}>
          <Icon name="library" />
          <span className="truncate">{u.name}</span>
        </li>
      ))}
      {related?.document && (
        <li className="flex h-8 min-w-0 items-center gap-1 px-2 text-fg2" title={`You said: ${related.document}. It will be in Documents.`}>
          <Icon name="file" />
          Document
        </li>
      )}
    </ul>
  );
}
