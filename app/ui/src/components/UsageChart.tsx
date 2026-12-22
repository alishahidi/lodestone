import { useState, type KeyboardEvent } from "react";
import type { DayUse, Series, UsageChart as Chart } from "@/bindings";
import { cn } from "@/lib/cn";
import { formatTokens } from "@/lib/format";
import { Button } from "./Button";
import { DataTable, type Column } from "./DataTable";
import { Section } from "./Section";

const PLOT = 200;
/** Space above the highest value, for the text of the limit. */
const HEADROOM = 20;
const AXIS = 48;

const total = (day: DayUse) => day.tokens.reduce((a, b) => a + b, 0);

/** "Tue 22". */
function dayName(at: number): string {
  const d = new Date(at);
  return `${d.toLocaleDateString("en", { weekday: "short" })} ${d.getDate()}`;
}

/** Round steps for an axis from zero to `max`: 4 to 7 lines. */
export function axisSteps(max: number): number[] {
  if (max <= 0) return [0];
  const power = 10 ** Math.floor(Math.log10(max / 4));
  const size = [1, 2, 2.5, 5, 10].map((n) => n * power).find((n) => max / n <= 6) ?? max;
  const step = Math.max(1, size);
  return Array.from({ length: Math.floor(max / step + 1e-9) + 1 }, (_, i) => i * step);
}

/** The limit is drawn where it helps to compare: not when it would press the bars flat. */
export function shownLimit(limit: number | undefined, highest: number): number | undefined {
  return limit !== undefined && limit <= highest * 4 ? limit : undefined;
}

/** Everything else together has no colour of its own. */
const colour = (series: Series | undefined) => (!series || series.rest ? "var(--fg3)" : `var(--c${series.colour + 1})`);

function Legend({ series }: { series: Series[] }) {
  return (
    <ul className="flex min-w-0 flex-wrap items-center gap-x-4 text-xs">
      {series.map((s, i) => (
        <li key={i} className="flex min-w-0 items-center gap-2">
          <i className="size-2.5 shrink-0 rounded-[2px]" style={{ background: colour(s) }} />
          <span className="max-w-40 truncate">{s.name}</span>
        </li>
      ))}
    </ul>
  );
}

function parts(series: Series[], day: DayUse): string {
  const used = series.map((s, i) => ({ name: s.name, tokens: day.tokens[i] ?? 0 })).filter((p) => p.tokens > 0);
  return used.map((p) => `${p.name} ${formatTokens(p.tokens)}`).join(", ");
}

/** A line across the plot, with what it stands for on the left. */
function GridLine({ at, bottom }: { at: number; bottom: number }) {
  return (
    <>
      <div className="absolute inset-x-0 border-t border-line" style={{ bottom }} />
      <span className="absolute w-10 text-right text-xs text-fg3" style={{ left: -AXIS, bottom: bottom - 8 }}>
        {at === 0 ? "0" : formatTokens(at).replace(/(\.\d)0M$/, "$1M")}
      </span>
    </>
  );
}

interface PlotProps {
  chart: Chart;
  limit?: { tokens: number; label: string };
}

function Plot({ chart: { series, days }, limit }: PlotProps) {
  const last = days.length - 1;
  const [chosen, setChosen] = useState(last);
  const at = Math.min(chosen, last);
  const day = days[at];
  if (!day) return null;
  const highest = Math.max(...days.map(total));
  const line = shownLimit(limit?.tokens, highest);
  const top = Math.max(highest, line ?? 0);
  const px = (tokens: number) => (top > 0 ? (tokens / top) * (PLOT - HEADROOM) : 0);

  /** One stop for the Tab key; the arrows go from day to day. */
  const move = (e: KeyboardEvent<HTMLElement>) => {
    const to = { ArrowLeft: at - 1, ArrowRight: at + 1, Home: 0, End: last }[e.key];
    if (to === undefined) return;
    e.preventDefault();
    e.currentTarget.querySelectorAll<HTMLElement>("button")[Math.max(0, Math.min(last, to))]?.focus();
  };

  return (
    <>
      <p className="flex min-h-10 min-w-0 flex-wrap items-center gap-x-4">
        <b>{dayName(day.at)}</b>
        <span>{formatTokens(total(day))} tokens</span>
        <span className="min-w-0 text-fg2 [overflow-wrap:anywhere]">{parts(series, day)}</span>
      </p>
      <div className="relative" style={{ height: PLOT, marginLeft: AXIS }}>
        {axisSteps(top).map((step) => (
          <GridLine key={step} at={step} bottom={px(step)} />
        ))}
        <div className="absolute inset-0 flex" role="group" aria-label="Days" onKeyDown={move}>
          {days.map((d, i) => (
            <button
              key={d.at}
              type="button"
              className="daycol"
              tabIndex={i === at ? 0 : -1}
              aria-label={`${dayName(d.at)}, ${formatTokens(total(d))} tokens. ${parts(series, d)}`}
              onMouseEnter={() => setChosen(i)}
              onFocus={() => setChosen(i)}
            >
              <span className="flex w-5 flex-col-reverse gap-0.5 overflow-hidden rounded-t-[4px]">
                {d.tokens.map((tokens, k) =>
                  tokens > 0 ? (
                    <i
                      key={k}
                      className="block"
                      style={{ height: Math.max(1, px(tokens)), background: colour(series[k]), opacity: i === at ? 1 : 0.9 }}
                    />
                  ) : null,
                )}
              </span>
            </button>
          ))}
        </div>
        {line !== undefined && (
          <div className="pointer-events-none absolute inset-x-0" style={{ bottom: px(line) }}>
            <div className="border-t-[1.5px] border-dashed border-fg2" />
            <span className="absolute right-0 bottom-1 bg-bg px-1 text-xs text-fg2">{limit?.label}</span>
          </div>
        )}
      </div>
      <div className="flex" style={{ marginLeft: AXIS }} aria-hidden>
        {days.map((d, i) => (
          <span key={d.at} className={cn("flex-1 pt-1 text-center text-xs", i === at ? "font-bold" : "text-fg3")}>
            {new Date(d.at).getDate()}
          </span>
        ))}
      </div>
    </>
  );
}

function DaysTable({ chart: { series, days }, label }: { chart: Chart; label: string }) {
  const columns: Column<DayUse>[] = [
    { key: "day", header: "Day", cell: (d) => dayName(d.at) },
    ...series.map(
      (s, i): Column<DayUse> => ({
        key: String(i),
        header: s.name,
        align: "right",
        cell: (d) => formatTokens(d.tokens[i] ?? 0),
      }),
    ),
    { key: "total", header: "Total", align: "right", cell: (d) => formatTokens(total(d)) },
  ];
  return <DataTable columns={columns} rows={days.toReversed()} rowKey={(d) => String(d.at)} label={label} />;
}

/** Tokens per day as stacked bars, or as a table. */
export function UsageChart({ title, ...plot }: PlotProps & { title: string }) {
  const [table, setTable] = useState(false);
  const { chart } = plot;
  const used = chart.series.length > 0;
  return (
    <Section
      title={title}
      action={
        used && (
          <div className="flex min-w-0 items-center gap-2">
            {!table && <Legend series={chart.series} />}
            <Button variant="quiet" onClick={() => setTable(!table)}>
              {table ? "Show chart" : "Show table"}
            </Button>
          </div>
        )
      }
    >
      {!used && <p className="py-3 text-fg2">Nothing was used in these days.</p>}
      {used && (table ? <DaysTable chart={chart} label={title} /> : <Plot {...plot} />)}
    </Section>
  );
}
