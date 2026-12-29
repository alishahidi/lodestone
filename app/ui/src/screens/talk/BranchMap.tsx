import type { ReactNode } from "react";
import type { WalkStep, WalkView } from "@/bindings";
import { StatusLabel } from "@/components/Status";
import { plural } from "@/lib/format";
import { stepNames, stepStatus } from "@/lib/walks";

const cutTo = (name: string, most: number) => (name.length > most ? `${name.slice(0, most - 1)}…` : name);

/** What came of a step in a few words. */
function short(step: WalkStep): string {
  if (step.state === "needs_you") return "waits for you";
  if (step.state === "skipped") return "left out";
  if (step.kind === "changes" && step.state === "done") return plural(step.files.length, "file");
  const missing = (step.fits ?? []).filter((f) => f.state === "missing").length;
  if (missing > 0) return `${missing} missing`;
  if (step.safety && step.safety.risks.length > 0) return plural(step.safety.risks.length, "point");
  if (step.checks.some((c) => c.status === "failed")) return "failed";
  return "";
}

/** Two branches as lines, the safe copy between them, and how far the merge is. */
export function BranchMap({ view: { walk } }: { view: WalkView }) {
  const { merge, steps } = walk;
  if (!merge) return null;
  const land = steps.find((s) => s.kind === "land");
  const isIn = land?.state === "done";
  const isMade = steps.some((s) => s.kind === "prepare" && s.state === "done");
  const dot = (x: number, y: number, colour: string, isFull = true): ReactNode => <circle key={`${x} ${y}`} cx={x} cy={y} r="6" fill={isFull ? colour : "var(--sunk)"} stroke={colour} strokeWidth="2.5" />;
  const from = merge.remote ? `${merge.remote}/${merge.from}` : merge.from;
  const parts = steps.filter((s) => ["prepare", "changes", "fits", "safe", "test", "land"].includes(s.kind));
  return (
    <div className="flex min-w-0 flex-col gap-3">
      <p className="sr-only">{`${from} goes into ${merge.into}. ${isIn ? "It is there now." : "It is only in a safe copy."}`}</p>
      <svg className="branchmap" viewBox="0 0 520 190" aria-hidden="true">
        <path className="l" stroke="var(--ready)" d="M20 40H300" />
        <path className="l" stroke="var(--acc)" d={`M20 150H${isIn ? 490 : 420}`} />
        <path className="l" stroke="var(--verify)" d="M180 150C220 150 210 95 250 95H400" />
        <path className="l" stroke="var(--ready)" strokeOpacity=".7" d="M300 40C330 40 320 95 345 95" />
        {isIn && <path className="l" stroke="var(--verify)" d="M400 95C440 95 420 150 460 150" />}
        {[60, 180, 240, 300].map((x) => dot(x, 40, "var(--ready)"))}
        {dot(60, 150, "var(--acc)")}
        {dot(180, 150, "var(--acc)")}
        {dot(345, 95, "var(--verify)", isMade)}
        {isIn && dot(460, 150, "var(--verify)")}
        <text x="20" y="22"><title>{from}</title>{cutTo(from, 52)}</text>
        <text x="410" y="99">safe copy</text>
        <text x="20" y="178"><title>{merge.into}</title>{cutTo(merge.into, 52)}</text>
      </svg>
      <ul>
        {parts.map((s, i) => (
          <li key={i} className="li">
            <StatusLabel status={stepStatus(s)} className="min-w-0 whitespace-normal">{s.kind === "land" ? `On ${merge.into}` : stepNames[s.kind]}</StatusLabel>
            <span className="ml-auto shrink-0 text-xs text-fg2">{short(s)}</span>
          </li>
        ))}
      </ul>
    </div>
  );
}
