import { useEffect, useId, useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";
import { cn } from "@/lib/cn";

/** Space between two rows, as in the `gap-2` of the list. */
const GAP = 8;
/** How far the pointer moves before a press becomes a drag. */
const SLOP = 4;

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
  onMove: (from: number, to: number) => void;
  /** One link or button for each row: it has the focus. Give it `describedBy`, which says how to move the row. */
  renderItem: (item: T, describedBy: string) => ReactNode;
}) {
  const hintId = useId();
  const list = useRef<HTMLUListElement>(null);
  const taken = useRef<Taken | null>(null);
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
    return () => window.removeEventListener("keydown", onKey);
  }, [dragging]);

  const move = (from: number, to: number) => {
    const item = items[from];
    if (!item || to === from || to < 0 || to >= items.length) return;
    onMove(from, to);
    setSaid(`${getName(item)} is now ${to + 1} of ${items.length}.`);
  };

  const onPointerDown = (e: PointerEvent, id: string, from: number) => {
    if (e.button !== 0 || e.pointerType === "touch" || !list.current) return;
    const rows = Array.from(list.current.children, (row) => {
      const { offsetTop, offsetHeight } = row as HTMLElement;
      return { top: offsetTop, height: offsetHeight };
    });
    dropped.current = false;
    taken.current = { id, from, pointer: e.clientY - list.current.getBoundingClientRect().top, rows };
  };

  const onPointerMove = (e: PointerEvent<HTMLElement>) => {
    const start = taken.current;
    const own = start?.rows[start.from];
    if (!start || !own || !list.current) return;
    // Measured from the list, so that it is also right after scrolling.
    const offset = e.clientY - list.current.getBoundingClientRect().top - start.pointer;
    if (!drag && Math.abs(offset) < SLOP) return;
    if (!drag) e.currentTarget.setPointerCapture(e.pointerId);
    dropped.current = true;
    const middle = own.top + own.height / 2 + offset;
    const others = start.rows.filter((_, i) => i !== start.from);
    const to = others.filter((row) => row.top + row.height / 2 < middle).length;
    setDrag({ id: start.id, from: start.from, to, offset, height: own.height });
  };

  const onPointerUp = () => {
    // The list can have changed since the row was taken.
    if (drag && items[drag.from] && getId(items[drag.from]!) === drag.id) move(drag.from, drag.to);
    cancel();
  };

  const onKeyDown = (e: KeyboardEvent, index: number) => {
    if (!e.altKey || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return;
    e.preventDefault();
    move(index, e.key === "ArrowUp" ? index - 1 : index + 1);
  };

  return (
    <>
      <ul ref={list} aria-label={label} className="relative flex min-w-0 flex-col gap-2">
        {items.map((item, i) => {
          const id = getId(item);
          return (
            <li
              key={id}
              title={hint}
              className={cn("min-w-0 cursor-grab select-none", drag?.id === id && "relative z-10 cursor-grabbing [&>*]:border-fg3")}
              // Rows slide aside only during a drag. After it they are in their new places at once.
              style={drag ? { transform: `translateY(${shift(i, drag)}px)`, transition: drag.id === id ? "none" : "transform 0.15s ease" } : undefined}
              onPointerDown={(e) => onPointerDown(e, id, i)}
              onPointerMove={onPointerMove}
              onPointerUp={onPointerUp}
              onPointerCancel={cancel}
              onKeyDown={(e) => onKeyDown(e, i)}
              onClickCapture={(e) => {
                if (!dropped.current) return;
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
