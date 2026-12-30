import { useEffect, useId, useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";
import { cn } from "@/lib/cn";

/** Space between two rows, as in the `gap-2` of the list. */
const GAP = 8;
/** How far the pointer moves before a press becomes a drag. */
const SLOP = 4;
/** So near to the end of the view a drag scrolls it, by so much for each frame. */
const [EDGE, SPEED] = [48, 10];

/** Where a row was when it was taken, in pixels from the top of the list. */
interface Taken {
  id: string;
  from: number;
  pointer: number;
  rows: { top: number; height: number }[];
}

/** The row that is dragged: how far it was moved, and the place it would get. */
interface Drag {
  id: string;
  from: number;
  to: number;
  offset: number;
  height: number;
}

/** What scrolls around a list: a part of a place, or the whole page. */
function scrollerOf(list: HTMLElement): HTMLElement {
  for (let at = list.parentElement; at; at = at.parentElement) {
    if (at.scrollHeight > at.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(at).overflowY)) return at;
  }
  return document.getElementById("main") ?? document.documentElement;
}

/** Where the taken row would go when the pointer is at `clientY`. Measured from the list, so also right after scrolling. */
function dragTo({ id, from, pointer, rows }: Taken, list: HTMLElement, clientY: number): Drag | null {
  const own = rows[from];
  if (!own) return null;
  const offset = clientY - list.getBoundingClientRect().top - pointer;
  const middle = own.top + own.height / 2 + offset;
  const others = rows.filter((_, i) => i !== from);
  const to = others.filter((row) => row.top + row.height / 2 < middle).length;
  return { id, from, to, offset, height: own.height };
}

/** How far a row moves aside to show where the dragged one would go. */
function shift(index: number, drag: Drag): number {
  if (index === drag.from) return drag.offset;
  if (index > drag.from && index <= drag.to) return -(drag.height + GAP);
  if (index < drag.from && index >= drag.to) return drag.height + GAP;
  return 0;
}

const hint = "Drag, or press Alt and an arrow key, to change the order.";

/** A list whose order the user changes: with the mouse, or with Alt and the arrow keys. */
export function SortableList<T>({
  items,
  label,
  getId,
  getName,
  onMove,
  renderItem,
}: {
  items: T[];
  label: string;
  getId: (item: T) => string;
  /** What a screen reader calls the row that moved. */
  getName: (item: T) => string;
  /** Moves an item by so many places, and gives its new place. Nothing when it cannot go there. */
  onMove: (item: T, by: number) => number | undefined;
  /** One link or button for each row: it has the focus. Give it `describedBy`, which says how to move the row. */
  renderItem: (item: T, describedBy: string) => ReactNode;
}) {
  const hintId = useId();
  const list = useRef<HTMLUListElement>(null);
  const taken = useRef<Taken | null>(null);
  /** Where the pointer is during a drag. */
  const pointerY = useRef(0);
  /** The press that ends a drag is no click on the row. */
  const dropped = useRef(false);
  const [drag, setDrag] = useState<Drag | null>(null);
  const [said, setSaid] = useState("");

  const cancel = () => {
    taken.current = null;
    setDrag(null);
  };
  const dragging = drag !== null;
  useEffect(() => {
    if (!dragging) return;
    const onKey = (e: globalThis.KeyboardEvent) => e.key === "Escape" && cancel();
    window.addEventListener("keydown", onKey);
    const scroll = () => {
      frame = requestAnimationFrame(scroll);
      if (!taken.current || !list.current) return;
      const view = scrollerOf(list.current);
      const { top, bottom } = view.getBoundingClientRect();
      const before = view.scrollTop;
      if (pointerY.current > bottom - EDGE) view.scrollTop += SPEED;
      else if (pointerY.current < top + EDGE) view.scrollTop -= SPEED;
      if (view.scrollTop !== before) setDrag(dragTo(taken.current, list.current, pointerY.current));
    };
    let frame = requestAnimationFrame(scroll);
    return () => {
      window.removeEventListener("keydown", onKey);
      cancelAnimationFrame(frame);
    };
  }, [dragging]);

  /** The drag, while its row is still where it was taken: the work goes on meanwhile. */
  const shown = drag && items[drag.from] && getId(items[drag.from]!) === drag.id ? drag : null;

  const move = (item: T, by: number) => {
    const place = by === 0 ? undefined : onMove(item, by);
    if (place !== undefined) setSaid(`${getName(item)} is now ${place + 1} of ${items.length}.`);
  };

  const onPointerDown = (e: PointerEvent, id: string, from: number) => {
    dropped.current = false;
    setDrag(null);
    if (e.button !== 0 || e.pointerType === "touch" || !list.current) return;
    const rows = Array.from(list.current.children, (row) => {
      const { offsetTop, offsetHeight } = row as HTMLElement;
      return { top: offsetTop, height: offsetHeight };
    });
    taken.current = { id, from, pointer: e.clientY - list.current.getBoundingClientRect().top, rows };
  };

  const onPointerMove = (e: PointerEvent<HTMLElement>) => {
    if (!taken.current || !list.current) return;
    // The button was let go somewhere else.
    if ((e.buttons & 1) === 0) return cancel();
    const next = dragTo(taken.current, list.current, e.clientY);
    if (!next || (!drag && Math.abs(next.offset) < SLOP)) return;
    if (!drag) e.currentTarget.setPointerCapture(e.pointerId);
    dropped.current = true;
    pointerY.current = e.clientY;
    setDrag(next);
  };

  const onPointerUp = () => {
    if (shown) move(items[shown.from]!, shown.to - shown.from);
    cancel();
  };

  const onKeyDown = (e: KeyboardEvent, item: T) => {
    // Enter is a click too, and not the end of a drag.
    dropped.current = false;
    if (!e.altKey || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return;
    e.preventDefault();
    move(item, e.key === "ArrowUp" ? -1 : 1);
  };

  return (
    <>
      <ul ref={list} aria-label={label} className="relative flex min-w-0 flex-col gap-2">
        {items.map((item, i) => {
          const id = getId(item);
          return (
            <li
              key={id}
              data-move={id}
              title={hint}
              className={cn("min-w-0 cursor-grab select-none", shown?.id === id && "relative z-10 cursor-grabbing [&>*]:border-fg3")}
              // Rows slide aside during a drag.
              style={shown ? { transform: `translateY(${shift(i, shown)}px)`, transition: shown.id === id ? "none" : "transform var(--quick) var(--ease)" } : undefined}
              onPointerDown={(e) => onPointerDown(e, id, i)}
              onPointerMove={onPointerMove}
              onPointerUp={onPointerUp}
              onPointerCancel={cancel}
              onKeyDown={(e) => onKeyDown(e, item)}
              onClickCapture={(e) => {
                if (!dropped.current) return;
                dropped.current = false;
                e.preventDefault();
                e.stopPropagation();
              }}
              // The browser's own dragging of links would take over.
              onDragStart={(e) => e.preventDefault()}
            >
              {renderItem(item, hintId)}
            </li>
          );
        })}
      </ul>
      <span id={hintId} className="sr-only">
        {hint}
      </span>
      <span role="status" className="sr-only">
        {said}
      </span>
    </>
  );
}
