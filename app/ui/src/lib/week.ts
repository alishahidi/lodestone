import { formatDay } from "./timeline";

/** A week by the user's calendar, from Monday until just before the next one. */
export interface Week {
  from: number;
  until: number;
}

/** The week with this moment, or one so many weeks later. */
export function weekOf(at: number, later = 0): Week {
  const d = new Date(at);
  // Not by adding milliseconds: a day can have 23 or 25 hours.
  const day = d.getDate() - ((d.getDay() + 6) % 7) + 7 * later;
  const start = (more: number) => new Date(d.getFullYear(), d.getMonth(), day + more).getTime();
  return { from: start(0), until: start(7) };
}

const two = (n: number) => String(n).padStart(2, "0");

/** How a week stands in the address: its Monday, such as "2026-12-14". */
export function weekName({ from }: Week): string {
  const d = new Date(from);
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;
}

/** The week that an address names. This week when it names none, or one that is not there yet. */
export function weekFrom(name: string | null, now: number): Week {
  const [, y, m, d] = /^(\d{4})-(\d\d)-(\d\d)$/.exec(name ?? "") ?? [];
  const at = new Date(Number(y), Number(m) - 1, Number(d)).getTime();
  return weekOf(Number.isNaN(at) || at > now ? now : at);
}

/** "Week of 14 Dec". */
export const weekTitle = ({ from }: Week, now: number) => `Week of ${formatDay(from, now)}`;
