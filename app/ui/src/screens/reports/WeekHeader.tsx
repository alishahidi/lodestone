import { useEffect, useRef } from "react";
import { useSearchParams } from "react-router";
import { Button } from "@/components/Button";
import { CopyButton } from "@/components/CopyButton";
import { Icon } from "@/components/Icon";
import { useNow } from "@/lib/useNow";
import { weekFrom, weekName, weekOf, weekTitle, type Week } from "@/lib/week";

/** The week that the address names, so that "back" and a reload keep it. */
export function useWeek(): { week: Week; title: string; now: number } {
  const [params] = useSearchParams();
  const now = useNow();
  const name = params.get("week");
  const week = weekFrom(name, now);
  return { week, title: weekTitle(week, now), now };
}

/** The week with a way to the ones before and after, and the report as text. `since` is when there was nothing before. */
export function WeekHeader({ week, title, now, since, markdown, isPage = false }: { week: Week; title: string; now: number; since: number; markdown: string | null; isPage?: boolean }) {
  const [, setParams] = useSearchParams();
  const isFirst = week.from <= since;
  const isLast = week.until > now;
  // The address changes a moment after a click, and the second one of two counts too.
  const { from: start, until: end } = week;
  const newest = useRef({ from: start, until: end });
  useEffect(() => {
    newest.current = { from: start, until: end };
  }, [start, end]);
  const go = (weeks: number) => {
    const { from, until } = newest.current;
    if (weeks < 0 ? from <= since : until > now) return;
    const next = weekOf(from, weeks);
    newest.current = next;
    setParams(next.until > now ? {} : { week: weekName(next) }, { replace: true });
  };
  const Heading = isPage ? "h1" : "h2";
  // Not `disabled`: that would lose the focus at the first and the last week.
  return (
    <div className="flex min-h-8 min-w-0 flex-wrap items-center gap-2">
      <Heading className={isPage ? "text-xl font-bold" : "text-base font-bold"}>{title}</Heading>
      {/* Not in the heading, which would have no name then. */}
      <span role="status" className="sr-only">
        {title}
      </span>
      <Button variant="quiet" iconOnly aria-label="Previous week" aria-disabled={isFirst} onClick={() => go(-1)}>
        <Icon name="chev" className="rotate-180" />
      </Button>
      <Button variant="quiet" iconOnly aria-label="Next week" aria-disabled={isLast} onClick={() => go(1)}>
        <Icon name="chev" />
      </Button>
      {markdown && (
        <span className="ml-auto">
          <CopyButton text={markdown} label="Copy as Markdown" />
        </span>
      )}
    </div>
  );
}
