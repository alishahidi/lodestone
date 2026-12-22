import { useMemo, useState, type ReactNode } from "react";
import { cn } from "@/lib/cn";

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

/** A table on hairlines. The first cell of each row is its header for screen readers. */
export function DataTable<T>({
  columns,
  rows,
  rowKey,
  label,
  footer,
}: {
  columns: Column<T>[];
  rows: T[];
  rowKey: (row: T) => string;
  label: string;
  footer?: ReactNode[];
}) {
  const [by, setBy] = useState<SortBy | null>(null);
  const sorted = useMemo(() => {
    const compare = by && columns.find((c) => c.key === by.key)?.sort;
    return compare ? [...rows].sort((a, b) => compare(a, b) * by.dir) : rows;
  }, [rows, columns, by]);
  const toggle = (key: string) => setBy({ key, dir: by?.key === key && by.dir === 1 ? -1 : 1 });

  return (
    <table className="tbl" aria-label={label}>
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
                <button type="button" className="cursor-pointer" onClick={() => toggle(c.key)}>
                  {c.header}
                </button>
              ) : (
                <span className="block truncate" title={c.header}>
                  {c.header}
                </span>
              )}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {sorted.map((r) => (
          <tr key={rowKey(r)}>
            {columns.map((c, i) => {
              const cls = columnClass(c);
              return i === 0 ? (
                <th key={c.key} scope="row" className={cls}>
                  {c.cell(r)}
                </th>
              ) : (
                <td key={c.key} className={cls}>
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
}
