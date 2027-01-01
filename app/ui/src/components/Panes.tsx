import { useState, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";
import { cn } from "@/lib/cn";
import { useWidth } from "@/lib/useWidth";
import { usePanes } from "@/stores/panes";
import { Button } from "./Button";
import { Icon } from "./Icon";

/** Below this width, in pixels, there is no room for two parts beside each other. */
const NARROW = 640;
/** Below this one the part at the right covers the others. */
const TIGHT = 960;
/** The narrowest and the widest that a side can be made. */
const LEAST = 180;
const MOST = { left: 520, right: 760 };

/** The border of a side. The mouse and the arrow keys move it. */
function Grip({ name, side, usual }: { name: string; side: "left" | "right"; usual: number }) {
  const key = `${name} ${side}`;
  const width = usePanes((s) => s.widths[key]) ?? usual;
  const setWidth = usePanes((s) => s.setWidth);
  const [from, setFrom] = useState<{ x: number; width: number } | null>(null);
  const set = (to: number) => setWidth(key, Math.round(Math.min(MOST[side], Math.max(LEAST, to))));
  const grows = side === "left" ? 1 : -1;
  const move = (e: PointerEvent) => from && set(from.width + (e.clientX - from.x) * grows);
  const keys = (e: KeyboardEvent) => {
    const step = { ArrowLeft: -16, ArrowRight: 16 }[e.key];
    if (!step) return;
    e.preventDefault();
    set(width + step * grows);
  };
  return (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label={`Width of the ${side} side`}
      aria-valuemin={LEAST}
      aria-valuemax={MOST[side]}
      aria-valuenow={width}
      tabIndex={0}
      title="Pull to change the width. A double click takes the usual one."
      className={cn("grip", side === "left" && "after", from && "moves")}
      onPointerDown={(e) => (e.currentTarget.setPointerCapture(e.pointerId), setFrom({ x: e.clientX, width }))}
      onPointerMove={move}
      onPointerUp={() => setFrom(null)}
      onPointerCancel={() => setFrom(null)}
      onDoubleClick={() => setWidth(key, undefined)}
      onKeyDown={keys}
    />
  );
}

/** Up to three parts of a place beside each other, each with its own scrolling. In a narrow window one is seen at a time. */
export function Panes({ name, left, leftLabel = "", leftWidth = 280, main, mainLabel, isMainOpen: isOpened = false, onBack, right, rightLabel = "Details", rightWidth = 320, isRightOpen = false, onCloseRight, hasOwnClose = false }: {
  /** The widths are kept under it. */
  name: string;
  /** Without it the main part begins at the left. */
  left?: ReactNode;
  leftLabel?: string;
  leftWidth?: number;
  main: ReactNode;
  mainLabel: string;
  /** Which of the first two is seen in a narrow window. */
  isMainOpen?: boolean;
  onBack?: () => void;
  right?: ReactNode;
  rightLabel?: string;
  rightWidth?: number;
  /** Whether it is seen where it covers the others. */
  isRightOpen?: boolean;
  onCloseRight?: () => void;
  /** The part at the right has a button of its own that closes it. */
  hasOwnClose?: boolean;
}) {
  const hasLeft = left !== undefined;
  const isMainOpen = isOpened || !hasLeft;
  const [box, width] = useWidth<HTMLDivElement>();
  const isNarrow = width > 0 && width < NARROW;
  const isTight = width > 0 && width < TIGHT;
  const widths = usePanes((s) => s.widths);
  const covers = right !== undefined && isTight;
  return (
    <div ref={box} className="panes">
      {hasLeft && (!isNarrow || !isMainOpen) && (
        <section aria-label={leftLabel} className="paneside" style={isNarrow ? { flex: 1 } : { width: widths[`${name} left`] ?? leftWidth, flex: "none" }}>
          {left}
          {!isNarrow && <Grip name={name} side="left" usual={leftWidth} />}
        </section>
      )}
      {(!isNarrow || isMainOpen) && (
        <section aria-label={mainLabel} className="paneside main">
          {isNarrow && hasLeft && (
            <div className="flex shrink-0 border-b border-line px-2 py-1">
              <Button variant="quiet" onClick={onBack}><Icon name="chev" className="rotate-180" />{leftLabel}</Button>
            </div>
          )}
          {main}
        </section>
      )}
      {right !== undefined && (!covers || isRightOpen) && (
        <section aria-label={rightLabel} className={cn("paneside right", covers && "covers")} style={covers ? undefined : { width: widths[`${name} right`] ?? rightWidth, flex: "none" }}>
          {!covers && <Grip name={name} side="right" usual={rightWidth} />}
          {covers && !hasOwnClose && (
            <div className="flex shrink-0 justify-end border-b border-line px-2 py-1">
              <Button variant="quiet" onClick={onCloseRight}><Icon name="x" />Close</Button>
            </div>
          )}
          {right}
        </section>
      )}
    </div>
  );
}
