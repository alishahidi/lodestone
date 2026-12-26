import { useEffect, useState, type ReactNode } from "react";
import { cn } from "@/lib/cn";
import { useLate } from "@/lib/useLate";

/** A grey placeholder line while data loads. */
export function Skeleton({ width = "100%", height = 12, className }: { width?: string; height?: number; className?: string }) {
  return <span className={cn("skel shrink-0", className)} aria-hidden style={{ width, height }} />;
}

/** The form of what comes. */
export type Shape = "text" | "list" | "table" | "form" | "board" | "panes" | "split" | "chart" | "numbers" | "map";

const widths = ["62%", "48%", "70%", "55%", "40%"];
const widthOf = (i: number) => widths[i % widths.length]!;
const some = (n: number, one: (i: number) => ReactNode) => Array.from({ length: n }, (_, i) => one(i));

const List = ({ rows }: { rows: number }) => (
  <div>
    {some(rows, (i) => (
      <div key={i} className="li gap-4">
        <Skeleton width="56px" />
        <span className="flex-1"><Skeleton width={widthOf(i)} /></span>
        <Skeleton width="72px" />
      </div>
    ))}
  </div>
);

/** Draws each form, with about so many rows. */
export const shapes: Record<Shape, (rows: number) => ReactNode> = {
  text: (rows) => <div className="flex flex-col gap-4 py-2">{some(rows, (i) => <Skeleton key={i} width={i === rows - 1 ? "60%" : "100%"} />)}</div>,
  list: (rows) => <List rows={rows} />,
  table: (rows) => (
    <div>
      {some(rows + 1, (i) => (
        <div key={i} className="flex h-10 items-center gap-6 border-b border-line">
          {some(5, (c) => <span key={c} className="flex-1"><Skeleton width={i === 0 ? "40%" : widthOf(i + c)} height={i === 0 ? 8 : 12} /></span>)}
        </div>
      ))}
    </div>
  ),
  form: (rows) => (
    <div className="flex flex-col gap-4 py-3">
      {some(rows, (i) => <div key={i} className="flex flex-col gap-2"><Skeleton width="120px" height={10} /><Skeleton height={32} /></div>)}
    </div>
  ),
  board: (rows) => (
    <div className="grid min-h-100 grid-cols-6 gap-3">
      {some(6, (c) => (
        <div key={c} className="flex min-w-0 flex-col gap-2 border-t border-line2 pt-3">
          <span className="pb-3"><Skeleton width="60%" /></span>
          {some(Math.max(1, (rows - c * 2) % 5), (i) => <Skeleton key={i} height={76} />)}
        </div>
      ))}
    </div>
  ),
  panes: () => (
    <div className="grid flex-1 grid-cols-2 gap-4">
      {some(2, (i) => <div key={i} className="flex min-h-80 flex-col gap-4 rounded border border-line p-3"><Skeleton width="40%" /><Skeleton width="70%" /><Skeleton height={24} /><Skeleton width="90%" /><Skeleton width="60%" /></div>)}
    </div>
  ),
  split: (rows) => (
    <div className="grid grid-cols-[minmax(0,280px)_minmax(0,1fr)] gap-6">
      <List rows={rows} />
      <div className="flex flex-col gap-4 py-3">{some(rows, (i) => <Skeleton key={i} width={widthOf(i)} />)}</div>
    </div>
  ),
  chart: (rows) => <div className="flex flex-col gap-6"><Skeleton height={200} /><List rows={rows} /></div>,
  map: () => (
    <div className="grid grid-cols-[repeat(3,180px)] gap-x-16 gap-y-12 pt-4">{some(6, (i) => <Skeleton key={i} height={64} className={i === 4 ? "invisible" : undefined} />)}</div>
  ),
  numbers: (rows) => (
    <div className="grid grid-cols-2 gap-4">
      {some(rows, (i) => <div key={i} className="flex h-11 flex-col justify-between py-1"><Skeleton width="64px" height={10} /><Skeleton width="88px" height={18} /></div>)}
    </div>
  ),
};

/** After so long the user is told in words what is waited for. */
const SLOW = 10_000;

/** What waits is said, and drawn in grey, only when it takes a while. Its room is there at once, so nothing jumps. */
export function Waits({ label, className, children }: { label: string; className?: string; children: ReactNode }) {
  const isLate = useLate();
  const [isSlow, setSlow] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setSlow(true), SLOW);
    return () => clearTimeout(timer);
  }, []);
  return (
    <div role="status" aria-busy="true" data-loading className={cn("min-w-0", className)}>
      {/* Grey shapes alone look like a program that hangs. */}
      {isSlow ? <p className="pb-3 text-fg2">{label}. This takes longer than usual.</p> : <span className="sr-only">{isLate && label}</span>}
      <div aria-hidden className={cn("flex min-w-0 flex-1 flex-col gap-6", isLate ? "appear" : "invisible")}>
        {children}
      </div>
    </div>
  );
}

/** The first line of a screen, in grey. */
const Title = () => (
  <div className="flex h-8 items-center justify-between gap-4">
    <Skeleton width="180px" height={20} />
    <Skeleton width="128px" height={32} />
  </div>
);

/** Grey shapes in the form of what comes, announced to screen readers as `label`. With `page` it is a whole screen. */
export function LoadingState({ label = "Loading", rows = 3, as = "text", page = false }: { label?: string; rows?: number; as?: Shape; page?: boolean }) {
  return (
    <Waits label={label}>
      {page && <Title />}
      {shapes[as](rows)}
    </Waits>
  );
}
