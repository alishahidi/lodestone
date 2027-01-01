import { useEffect, useState } from "react";
import { Link, useNavigate, useParams, useSearchParams } from "react-router";
import type { ChangeEntry, ProjectLink, ProjectSummary } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { StatusLabel } from "@/components/Status";
import { SureButton } from "@/components/SureButton";
import { errorMessage, isAppError } from "@/lib/errors";
import { plural } from "@/lib/format";
import { markPage } from "@/lib/markPage";
import { useChange, useChangePlanning, useDeleteChange, useStopChange } from "@/queries/changes";
import { useProjects } from "@/queries/hooks";
import { useLinks } from "@/queries/links";
import { WhatItDoes } from "@/components/WhatItDoes";
import { Elapsed, progressText } from "@/screens/project/plan/Progress";
import { listenForChanges, useChangeStore } from "@/stores/changes";
import { Describe } from "./Describe";
import { LiveView } from "./LiveView";
import { PlanView } from "./PlanView";
import { ReviewView } from "./ReviewView";
import { Steps, type ShownStep } from "./Steps";
import { isFinished, isReviewed } from "./words";

/** While Claude Code plans. Mounted only then, so "Stopping" is forgotten after it. */
function Planning({ entry: { change } }: { entry: ChangeEntry }) {
  const run = useChangeStore((s) => s.runs[change.id]);
  const stop = useStopChange(change.id);
  const isStopping = stop.isPending || stop.isSuccess;
  useEffect(() => {
    // The window can have been loaded again since the planning began.
    listenForChanges().catch(() => undefined);
  }, []);
  return (
    <Steps at={1} actions={<Button busy={isStopping} onClick={() => stop.mutate()}>Stop</Button>}>
      <div className="flex min-w-0 flex-col">
        <div role="status">
          <StatusLabel status="in_progress" className="whitespace-normal">
            {progressText(run, `Claude Code looks into ${plural(change.parts.length, "project")}`)}
          </StatusLabel>
        </div>
        <Elapsed run={run} />
      </div>
      <WhatItDoes runId={run?.run_id} isLive className="max-w-[800px]" />
      <p className="max-w-[640px] whitespace-pre-wrap [overflow-wrap:anywhere]">{change.request}</p>
      <p className="text-fg2">You can go on with something else. The plan waits for you on the Overview.</p>
    </Steps>
  );
}

function Content({ entry, projects, links, home }: { entry: ChangeEntry; projects: ProjectSummary[]; links: ProjectLink[]; home: string }) {
  const { change } = entry;
  const navigate = useNavigate();
  const remove = useDeleteChange();
  const run = useChangePlanning(change.id);
  const [isEditing, setIsEditing] = useState(false);
  const isPlanning = run?.status === "pending" || entry.planning;
  const isApproved = change.state === "approved";
  const [search] = useSearchParams();
  const step = search.get("step");
  // Who comes when all is over wants to decide. Who watches the last task end stays where they are.
  const [first] = useState<ShownStep>(isFinished(change) ? "review" : "live");
  const shown: ShownStep = step === "plan" || step === "live" || step === "review" ? step : first;
  const isPlan = change.state === "planned" && !isEditing;
  const view = isPlanning ? "planning" : isApproved ? shown : isPlan ? "planned" : "describe";
  useEffect(() => {
    // What had the keyboard is gone with the last view.
    if (document.activeElement === document.body) document.getElementById("main")?.focus();
  }, [view]);

  if (isPlanning) return <Planning entry={entry} />;
  if (isApproved) {
    return (
      <>
        <Steps at={isReviewed(change) ? 4 : isFinished(change) ? 3 : 2} shown={shown} actions={<LinkButton to={home}>Back to the overview</LinkButton>}>
        {shown === "live" && <LiveView change={change} projects={projects} />}
        {shown === "plan" && <PlanView change={change} projects={projects} />}
        {shown === "review" && <ReviewView change={change} projects={projects} />}
        </Steps>
      </>
    );
  }
  const isStopped = isAppError(run?.error) && run.error.code === "cancelled";
  const problem = run?.error && !isStopped ? errorMessage(run.error) : change.problem;
  const planIsThere = change.state === "planned";
  return (
    <>
      <Steps at={isPlan ? 1 : 0} actions={
        <SureButton
          sure="Delete it now"
          busy={remove.isPending}
          onConfirm={() => {
            const isStill = markPage();
            remove.mutate(change, { onSuccess: () => void (isStill() && navigate(home, { replace: true })) });
          }}
        >
          Delete
        </SureButton>
      }>
      {problem && (
        <div className="band" role="alert">
          <StatusLabel status="failed">{planIsThere ? "Could not plan it again" : "Could not plan it"}</StatusLabel>
          <span className="min-w-0 flex-1 [overflow-wrap:anywhere]">{problem}</span>
        </div>
      )}
      {isStopped && (
        <p className="text-fg2" role="status">
          {planIsThere ? "You stopped it. This is the plan from before." : "You stopped it. Nothing was planned."}
        </p>
      )}
      {isPlan ? (
        <PlanView change={change} projects={projects} onBack={() => setIsEditing(true)} />
      ) : (
        <Describe workspaceId={change.workspace_id} projects={projects} links={links} change={change} onPlan={() => setIsEditing(false)}>
          {planIsThere && (
            <Button variant="quiet" onClick={() => setIsEditing(false)}>
              Back to the plan
            </Button>
          )}
        </Describe>
      )}
      </Steps>
    </>
  );
}

/** One request for several projects: to describe it, while it is planned, its plan, and its tasks. */
export function ChangeScreen() {
  const { ws = "", change: id = "" } = useParams();
  const found = useChange(id);
  const projects = useProjects(ws);
  const links = useLinks(ws);
  const setOpen = useChangeStore((s) => s.setOpen);
  useEffect(() => {
    setOpen(id);
    return () => setOpen(null);
  }, [id, setOpen]);
  const home = `/w/${ws}/overview`;
  if (found.data && projects.data) {
    return (
      <>
        <OldData title="Could not load it again" query={found} />
        <Content key={id} entry={found.data} projects={projects.data} links={links.data ?? []} home={home} />
      </>
    );
  }
  const failed = [found, projects].find((q) => q.isError);
  if (!failed) return <LoadingState page as="list" label="Loading the workspace task" rows={8} />;
  return (
    <div className="place">
      <div className="flex flex-col gap-4 p-4">
      <ErrorState title="Could not load this workspace task" error={failed.error} onRetry={() => void failed.refetch()} />
      <Link className="lk self-start" to={home}>
        Back to the overview
      </Link>
      </div>
    </div>
  );
}

/** Where a new one is described. */
export function NewChangeScreen() {
  const { ws = "" } = useParams();
  const projects = useProjects(ws);
  const links = useLinks(ws);
  if (projects.data) {
    return (
      <>
        <Steps at={0}>
        {/* Without the links nothing is chosen because of them, but the user still can. */}
        {links.isError && <OldData title="Could not load the links" query={links} />}
        <Describe key={ws} workspaceId={ws} projects={projects.data} links={links.data ?? []} />
        </Steps>
      </>
    );
  }
  if (!projects.isError) return <LoadingState page as="list" label="Loading the projects" rows={8} />;
  return <ErrorState title="Could not load the projects" error={projects.error} onRetry={() => void projects.refetch()} />;
}
