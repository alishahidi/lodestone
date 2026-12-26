import { useEffect, useMemo, useRef, useState, type ComponentProps, type ReactNode, type RefObject } from "react";
import { cn } from "@/lib/cn";
import { Icon } from "./Icon";

/** One column of a {@link DataTable}. */
export interface Column<T> {
  key: string;
  header: string;
  /** CSS width, for example "96px" or "30%". */
  width?: string;
  align?: "right";
  /** Extra classes for the header and every cell of the column. */
  className?: string;
  cell: (row: T) => ReactNode;
  /** Makes the header a sort button. */
  sort?: (a: T, b: T) => number;
}

interface SortBy {
  key: string;
  dir: 1 | -1;
}

function columnClass<T>(c: Column<T>): string | undefined {
  return cn(c.align === "right" && "r", c.className) || undefined;
}

/** Whether an element is wider than its frame. Then it scrolls, and the keyboard must be able to reach it. */
function useScrolls(): [RefObject<HTMLDivElement | null>, boolean] {
  const box = useRef<HTMLDivElement>(null);
  const [scrolls, setScrolls] = useState(false);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const look = new ResizeObserver(() => setScrolls(el.scrollWidth > el.clientWidth));
    look.observe(el);
    return () => look.disconnect();
  }, []);
  return [box, scrolls];
}

/** Room for a column in a narrow window. With less, numbers are cut. */
const COLUMN = 96;

/** A table on hairlines. In a narrow window it scrolls sideways in its own frame. The first cell of each row is its header for screen readers. */
export function DataTable<T>({
  columns,
  rows,
  rowKey,
  label,
  footer,
  rowProps,
}: {
  columns: Column<T>[];
  rows: T[];
  rowKey: (row: T) => string;
  label: string;
  footer?: ReactNode[];
  /** More for a row, such as its own menu. */
  rowProps?: (row: T) => ComponentProps<"tr">;
}) {
  const [by, setBy] = useState<SortBy | null>(null);
  const sorted = useMemo(() => {
    const compare = by && columns.find((c) => c.key === by.key)?.sort;
    return compare ? [...rows].sort((a, b) => compare(a, b) * by.dir) : rows;
  }, [rows, columns, by]);
  const toggle = (key: string) => setBy({ key, dir: by?.key === key && by.dir === 1 ? -1 : 1 });

  const [box, scrolls] = useScrolls();

  const table = (
    <table className="tbl" aria-label={label} style={{ minWidth: columns.length * COLUMN }}>
      <thead>
        <tr>
          {columns.map((c) => (
            <th
              key={c.key}
              scope="col"
              className={columnClass(c)}
              style={{ width: c.width }}
              aria-sort={by?.key === c.key ? (by.dir === 1 ? "ascending" : "descending") : undefined}
            >
              {c.sort ? (
                <button type="button" className="sorts" title={`Sort by ${c.header.toLowerCase()}`} onClick={() => toggle(c.key)}>
                  <span className="truncate">{c.header}</span>
                  <Icon name={by?.key === c.key ? (by.dir === 1 ? "up" : "down") : "sort"} />
                </button>
              ) : (
                <span dir="auto" className="block truncate" title={c.header}>
                  {c.header}
                </span>
              )}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {sorted.map((r) => (
          <tr key={rowKey(r)} {...rowProps?.(r)}>
            {columns.map((c, i) => {
              const cls = columnClass(c);
              return i === 0 ? (
                <th key={c.key} dir="auto" scope="row" className={cls}>
                  {c.cell(r)}
                </th>
              ) : (
                <td key={c.key} dir="auto" className={cls}>
                  {c.cell(r)}
                </td>
              );
            })}
          </tr>
        ))}
      </tbody>
      {footer && (
        <tfoot>
          <tr>
            {footer.map((f, i) => (
              <td key={i} className={columns[i]?.align === "right" ? "r" : undefined}>
                {f}
              </td>
            ))}
          </tr>
        </tfoot>
      )}
    </table>
  );
  return (
    <div ref={box} className="overflow-x-auto" {...(scrolls && { tabIndex: 0, role: "region", "aria-label": `${label}, scrolls sideways` })}>
      {table}
    </div>
  );
}
