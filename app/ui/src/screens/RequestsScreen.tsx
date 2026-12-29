import { useDeferredValue, useState } from "react";
import { Link, useParams } from "react-router";
import type { WalkView } from "@/bindings";
import { LinkButton } from "@/components/Button";
import { ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { Input } from "@/components/Field";
import { PageHeader } from "@/components/PageHeader";
import { Section, SectionEmpty } from "@/components/Section";
import { slimKey } from "@/frame/SlimBox";
import { talksOf } from "@/lib/talk";
import { isTalk, requestPath, titleOf } from "@/lib/walks";
import { useRecentWalks } from "@/queries/box";
import { useProjects } from "@/queries/hooks";
import { homeKey } from "@/stores/box";
import { usePlanning } from "@/stores/planning";
import { talkKey } from "./talk/TalkBox";
import { RequestRow } from "./project/request/Requests";

const groups: { title: string; has: (v: WalkView) => boolean }[] = [
  { title: "Needs you", has: (v) => v.walk.state === "needs_you" || v.walk.state === "stopped" },
  { title: "Working", has: (v) => v.walk.state === "running" },
  { title: "Talks", has: isTalk },
  { title: "Done", has: (v) => v.walk.state === "done" && !isTalk(v) },
];

/** Every request and talk of all projects, and words that were never sent. Nothing that was closed is lost. */
export function RequestsScreen() {
  const { ws: workspaceId = "" } = useParams();
  const walks = useRecentWalks(workspaceId);
  const projects = useProjects(workspaceId).data ?? [];
  const texts = usePlanning((s) => s.texts);
  const [find, setFind] = useState("");
  const word = useDeferredValue(find).trim().toLowerCase();
  const nameOf = (id: string) => projects.find((p) => p.project.id === id)?.project.name ?? "";
  const drafts = [
    { id: homeKey(workspaceId), name: "First page", to: `/w/${workspaceId}` },
    ...projects.map(({ project: p }) => ({ id: p.id, name: p.name, to: `/p/${p.id}` })),
    // What was typed below a talk, and below a place.
    ...talksOf(walks.data ?? []).map((t) => ({ id: talkKey(t.id), name: titleOf(t.first.walk.request), to: requestPath(t.first) })),
    { id: slimKey(workspaceId), name: "Below a page", to: `/w/${workspaceId}/live` },
  ].filter((d) => texts[d.id]?.trim());
  const fits = (...words: string[]) => word === "" || words.some((w) => w.toLowerCase().includes(word));
  const shown = (walks.data ?? []).filter(({ walk }) => fits(walk.request, nameOf(walk.project_id), ...walk.talk.flatMap((t) => [t.question, t.answer])));
  const open = drafts.filter((d) => fits(texts[d.id] ?? "", d.name));
  const isEmpty = walks.data?.length === 0 && drafts.length === 0;
  return (
    <>
      <PageHeader title="All my work">
        <LinkButton variant="primary" to={`/w/${workspaceId}`} state={{ write: true }}>New</LinkButton>
      </PageHeader>
      {walks.isError && !walks.data && <ErrorState title="Could not load your work" error={walks.error} onRetry={() => void walks.refetch()} />}
      {walks.isPending && <LoadingState as="list" label="Loading your work" rows={6} />}
      {walks.data && <OldData title="Could not load them again" query={walks} />}
      {isEmpty && <SectionEmpty>Everything that you ask for is found here, also when it is done.</SectionEmpty>}
      {!isEmpty && walks.data && (
        <div className="flex min-w-0 flex-col gap-6">
          <Input type="search" aria-label="Find in your work" placeholder="Find by words, answers or project" className="max-w-[420px]" value={find} onChange={(e) => setFind(e.target.value)} />
          {open.length > 0 && (
            <Section title="Drafts" note={open.length}>
              <ul>
                {open.map((d) => (
                  <li key={d.id}>
                    <Link className="li rowbtn" to={d.to} state={{ write: true }}>
                      <span dir="auto" className="min-w-0 flex-1 truncate" title={texts[d.id]}>{titleOf(texts[d.id] ?? "")}</span>
                      <span className="shrink-0 text-fg3">{d.name}</span>
                    </Link>
                  </li>
                ))}
              </ul>
            </Section>
          )}
          {groups.map(({ title, has }) => {
            const found = shown.filter(has);
            return found.length > 0 && (
              <Section key={title} title={title} note={found.length}>
                <ul>{found.map((v) => <RequestRow key={v.walk.id} view={v} project={nameOf(v.walk.project_id)} />)}</ul>
              </Section>
            );
          })}
          {word !== "" && shown.length + open.length === 0 && <SectionEmpty>{`Nothing has "${find.trim()}".`}</SectionEmpty>}
        </div>
      )}
    </>
  );
}
