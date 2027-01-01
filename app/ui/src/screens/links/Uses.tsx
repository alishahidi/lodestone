import { useEffect, useState } from "react";
import { useNavigate } from "react-router";
import type { LinkCall, LinkCalls, Project, ProjectLink } from "@/bindings";
import { Button } from "@/components/Button";
import { Section, SectionEmpty } from "@/components/Section";
import { StatusLabel } from "@/components/Status";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/errors";
import { formatRelative, plural } from "@/lib/format";
import { useLookAtLinks } from "@/queries/links";
import { useCode } from "@/stores/code";
import { useBeginTalk } from "../useBeginTalk";
import { fitWords, fixWords, nameOf } from "./words";

/** So many that fit are seen at once; the others after a click. */
const SHOWN = 5;

/** A place such as `src/api.ts:12`, that opens the file on the page Code. */
function Place({ project, place }: { project: Project; place: string }) {
  const navigate = useNavigate();
  const path = place.replace(/:\d+$/, "");
  const open = () => {
    useCode.getState().change(project.id, (d) => ({ at: path, open: d.open.includes(path) ? d.open : [...d.open, path] }));
    void navigate(`/p/${project.id}/code`);
  };
  return (
    <button type="button" className="block min-h-6 max-w-full cursor-pointer text-left text-accent underline text-xs wrap-anywhere" title="Open this file" onClick={open}>
      <span dir="auto">{project.name}</span>: <span dir="ltr">{place}</span>
    </button>
  );
}

/** One use: what it is, where both sides have it, and whether it fits. */
function Use({ call, giver, user }: { call: LinkCall; giver: Project; user: Project }) {
  const begin = useBeginTalk(user);
  const { status, word } = fitWords[call.state];
  return (
    <li className={cn("flex min-w-0 flex-col items-start gap-1 border-b border-line py-2", call.state === "missing" && "text-fg")}>
      <span className="flex w-full min-w-0 items-baseline gap-2">
        <b dir="ltr" className="min-w-0 flex-1 wrap-anywhere">{call.name}</b>
        <StatusLabel status={status} className="shrink-0 text-xs">{word}</StatusLabel>
      </span>
      <Place project={user} place={call.place} />
      {call.there && call.state !== "missing" && <Place project={giver} place={call.there} />}
      {call.state !== "has" && <span dir="auto" className="wrap-anywhere text-fg2">{call.words}</span>}
      {call.state === "missing" && call.there && <span className="text-xs text-fg2 wrap-anywhere">{`${giver.name} had it in ${call.there}`}</span>}
      {call.state === "missing" && <Button variant="primary" aria-label={`Fix it: ${call.name}`} title={`A talk begins in ${user.name}. Nothing lands without you.`} onClick={() => begin(fixWords(call, giver.name, user.name))}>Fix it</Button>}
    </li>
  );
}

/** What stands behind one link. A link that nobody looked at yet is looked at now. */
export function Uses({ workspaceId, projects, link, looked, isLoaded }: { workspaceId: string; projects: Project[]; link: ProjectLink; looked: LinkCalls | undefined; isLoaded: boolean }) {
  const { mutate, isPending, error, isSuccess } = useLookAtLinks(workspaceId);
  const [isAll, setAll] = useState(false);
  const isNew = isLoaded && !looked;
  useEffect(() => {
    if (isNew) mutate(link.from_id);
  }, [isNew, link.id, link.from_id, mutate]);
  const giver = projects.find((p) => p.id === link.from_id);
  const user = projects.find((p) => p.id === link.to_id);
  const begin = useBeginTalk(giver ?? projects[0]!);
  if (!giver || !user) return null;
  const calls = looked?.calls ?? [];
  const open = calls.filter((c) => c.state !== "has");
  const fits = calls.filter((c) => c.state === "has");
  const shown = [...open, ...(isAll ? fits : fits.slice(0, SHOWN))];
  const count = (state: LinkCall["state"]) => calls.filter((c) => c.state === state).length;
  const said = [plural(calls.length, "use"), count("missing") > 0 && `${count("missing")} ${count("missing") === 1 ? "does" : "do"} not fit`, count("unclear") > 0 && `${count("unclear")} not sure`].filter(Boolean).join(", ");
  return (
    <Section
      title="What stands behind it"
      action={<Button variant="quiet" busy={isPending} title="Reads the files of both projects as they are now. Nothing is changed." onClick={() => mutate(link.from_id)}>Look again</Button>}
    >
      {looked && <p className="text-xs text-fg2">{`${calls.length > 0 ? said : "No use was seen in the files"} · looked at ${formatRelative(looked.looked_at)}`}</p>}
      {!looked && <SectionEmpty>{isPending ? "Reading the files of both projects" : isSuccess ? "The folder of one of the two could not be read." : "Nobody looked at the files yet."}</SectionEmpty>}
      {error && <p role="alert" className="text-failed wrap-anywhere">{errorMessage(error)}</p>}
      <ul aria-label={`Uses behind ${link.title}`}>{shown.map((c) => <Use key={c.name} call={c} giver={giver} user={user} />)}</ul>
      <span className="mt-2 flex flex-wrap gap-2">
        {fits.length > SHOWN && <Button variant="quiet" aria-expanded={isAll} onClick={() => setAll(!isAll)}>{isAll ? "Show fewer" : `Show all ${calls.length}`}</Button>}
        <Button title="Claude Code reads both projects and answers. Nothing is changed." onClick={() => begin(`What would break in ${user.name} if I change ${link.title} of ${giver.name}? Name each place with its file and line. Change nothing.`)}>What would break?</Button>
      </span>
    </Section>
  );
}

/** Every use of all projects, what does not fit first. A click on a link shows it beside. */
export function AllUses({ projects, links, calls, chosen, onChoose }: { projects: Project[]; links: ProjectLink[]; calls: LinkCalls[]; chosen: string | undefined; onChoose: (link: ProjectLink) => void }) {
  const rank = { missing: 0, unclear: 1, has: 2 };
  const rows = links
    .flatMap((link) => (calls.find((c) => c.link_id === link.id)?.calls ?? []).map((call) => ({ link, call })))
    .sort((a, b) => rank[a.call.state] - rank[b.call.state] || a.call.name.localeCompare(b.call.name));
  if (rows.length === 0) return <p className="p-4 text-fg2">No use was seen in the files yet.</p>;
  return (
    <ul aria-label="Every use" className="flex min-w-0 flex-col">
      {rows.map(({ link, call }) => (
        <li key={`${link.id} ${call.name}`}>
          <button type="button" aria-pressed={link.id === chosen} className={cn("rowbtn min-h-11 w-full min-w-0 gap-3", link.id === chosen && "on")} onClick={() => onChoose(link)}>
            <StatusLabel status={fitWords[call.state].status} className="w-28 shrink-0 text-xs">{fitWords[call.state].word}</StatusLabel>
            <span className="min-w-0 flex-1">
              <b dir="ltr" className="block truncate" title={call.name}>{call.name}</b>
              <span className="block truncate text-xs text-fg2" title={call.place}>{`${nameOf(projects, link.to_id)} · ${call.place}`}</span>
            </span>
            <span className="min-w-0 max-w-40 truncate text-xs text-fg2">{nameOf(projects, link.from_id)}</span>
          </button>
        </li>
      ))}
    </ul>
  );
}
