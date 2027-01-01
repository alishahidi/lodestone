import { useId, useRef, type ReactNode } from "react";
import { useNavigate } from "react-router";
import type { ChangeSet, ProjectLink, ProjectSummary } from "@/bindings";
import { AttachButton, Attachments, useAttachments } from "@/components/Attachments";
import { useAtFiles } from "@/components/AtFiles";
import { Button } from "@/components/Button";
import { SendKey, WriteBox } from "@/components/WriteBox";
import { Section, SectionEmpty } from "@/components/Section";
import { errorMessage } from "@/lib/errors";
import { markPage } from "@/lib/markPage";
import { useDescribeChange } from "@/queries/changes";
import { useHealth } from "@/queries/hooks";
import { newKey, useChangeStore, type ChangeDraft } from "@/stores/changes";
import { suggest } from "./suggest";

/** What was asked for the last time. Every project was decided about then. */
const draftOf = (change: ChangeSet, projects: ProjectSummary[]): ChangeDraft => ({
  request: change.request,
  picked: Object.fromEntries(projects.map(({ project: { id } }) => [id, change.parts.some((p) => p.project_id === id)])),
});

interface Props {
  workspaceId: string;
  projects: ProjectSummary[];
  links: ProjectLink[];
  /** The one to describe again. Without it, a new one. */
  change?: ChangeSet;
  /** Called when what was written is being planned. */
  onPlan?: () => void;
  children?: ReactNode;
}

/** What should change, and in which projects. Some are chosen from the request, until the user decides. */
export function Describe({ workspaceId, projects: all, links, change, onPlan, children }: Props) {
  const key = change?.id ?? newKey(workspaceId);
  const written = useChangeStore((s) => s.drafts[key]);
  const write = useChangeStore((s) => s.write);
  const describe = useDescribeChange(workspaceId);
  const claudeMissing = useHealth().data?.claude.found === false;
  const navigate = useNavigate();
  const id = useId();
  const to = change ? ({ kind: "change", id: change.id } as const) : ({ kind: "workspace", id: workspaceId } as const);
  const { add, paste, isOver } = useAttachments(to, describe.isPending);

  const before = change && draftOf(change, all);
  const draft = written ?? before ?? { request: "", picked: {} };
  const projects = all.filter(({ project }) => project.status !== "archived" || draft.picked[project.id]);
  const hints = suggest(draft.request, projects.map((p) => p.project), links);
  const isPicked = (projectId: string) => draft.picked[projectId] ?? hints.get(projectId)?.isChosen ?? false;
  const chosen = projects.map((p) => p.project.id).filter(isPicked);
  const isChanged = change && (draft.request.trim() !== change.request || chosen.length !== change.parts.length || !change.parts.every((p) => isPicked(p.project_id)));
  const isPlanned = change?.state === "planned";
  const why = claudeMissing ? "Claude Code is not found" : !draft.request.trim() ? "Write what should change first" : chosen.length === 0 ? "Choose a project first" : undefined;

  const around = useRef<HTMLDivElement>(null);
  // Without a choice yet, every project can be meant.
  const looked = projects.map((p) => p.project).filter((p) => chosen.length === 0 || chosen.includes(p.id));
  const { write: writeRequest, list } = useAtFiles({
    projects: looked,
    text: draft.request,
    onChange: (request) => write(key, { ...draft, request }),
    around,
    label: "Files of the projects",
  });

  const start = () => {
    if (describe.isPending) return;
    const isStill = markPage();
    describe.mutate(
      { id: change?.id, request: draft.request, projectIds: chosen },
      {
        onSuccess: (kept) => {
          write(key, undefined);
          onPlan?.();
          if (!change && isStill()) void navigate(`/w/${workspaceId}/changes/${kept.id}`, { replace: true });
        },
      },
    );
  };

  return (
    <div className="cols grid-cols-[minmax(0,1.5fr)_minmax(0,1fr)] pt-2">
      <div className="flex min-w-0 flex-col gap-4">
        <div ref={around} className="flex flex-col gap-2">
          <div className="flex min-w-0 items-center gap-2">
            <label htmlFor={id} className="min-w-0 flex-1 text-xs text-fg2">
              What should change across your projects?
            </label>
            <AttachButton busy={describe.isPending} add={add} isOver={isOver} />
          </div>
          <WriteBox
            id={id}
            rows={6}
            className="text-base"
            value={draft.request}
            onChange={writeRequest}
            onSend={() => !why && start()}
            onPaste={paste}
            placeholder="Rename the field amount to amountMinor in billing-api, web-app and shared-lib. Values become minor units."
          />
          {!describe.isPending && list}
          <Attachments to={to} busy={describe.isPending} add={add} />
        </div>
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          <span className="min-w-0 flex-1 text-fg2">
            {isPlanned && isChanged ? "What you changed is not planned. A new plan takes the place of this one." : "Claude Code reads the chosen projects. It changes nothing."}
          </span>
          <span className="ml-auto flex items-center gap-2">
            <SendKey />
            {children}
            <Button variant="primary" disabled={Boolean(why)} why={why} aria-disabled={describe.isPending} onClick={start}>
              {isPlanned ? "Plan it again" : "Plan the workspace task"}
            </Button>
          </span>
        </div>
        {describe.error && (
          <p role="alert" className="text-failed">
            {errorMessage(describe.error)}
          </p>
        )}
      </div>
      <Section title="Projects" action={<span className="text-fg3">{`${chosen.length} chosen`}</span>}>
        {projects.length === 0 && <SectionEmpty>This workspace has no projects yet.</SectionEmpty>}
        <ul>
          {projects.map(({ project: p }) => (
            <li key={p.id}>
              <label className="li ck">
                <input
                  type="checkbox"
                  checked={isPicked(p.id)}
                  onChange={(e) => write(key, { ...draft, picked: { ...draft.picked, [p.id]: e.target.checked } })}
                />
                <span className="min-w-0 flex-1 truncate" title={p.name}>
                  {p.name}
                </span>
                <span className="min-w-0 text-right text-xs text-fg3 [overflow-wrap:anywhere]">{hints.get(p.id)?.why}</span>
              </label>
            </li>
          ))}
        </ul>
        <p className="pt-2 text-xs text-fg3">
          A project that your request names is chosen by itself. When it names only one, those linked to it are chosen too. Claude Code says which of them really change.
        </p>
      </Section>
    </div>
  );
}
