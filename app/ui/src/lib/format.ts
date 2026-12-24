/** 1234 → "1.2k", 3_400_000 → "3.40M". Millions keep two decimals so columns line up. */
export function formatTokens(n: number): string {
  const abs = Math.abs(n);
  if (abs >= 999_995_000) return `${(n / 1_000_000_000).toFixed(2)}B`;
  if (abs >= 999_950) return `${(n / 1_000_000).toFixed(2)}M`;
  if (abs >= 1_000) return `${(n / 1_000).toFixed(1).replace(/\.0$/, "")}k`;
  return String(Math.round(n));
}

/** The highest limit, as in the backend. */
const MAX_LIMIT = 1_000_000_000_000;

/** What a person types for tokens: "2M", "400k", "1.5 M", "2,000,000". Null when it is not a number of tokens. */
export function parseTokens(text: string): number | null {
  const match = /^(\d+(?:\.\d+)?|\d{1,3}(?:,\d{3})+)\s*([km]?)$/i.exec(text.trim());
  if (!match?.[1]) return null;
  const unit = { "": 1, k: 1_000, m: 1_000_000 }[(match[2] ?? "").toLowerCase()] ?? 1;
  const tokens = Math.round(Number(match[1].replaceAll(",", "")) * unit);
  return tokens > 0 && tokens <= MAX_LIMIT ? tokens : null;
}

/** Tokens that were used, never rounded up to a limit that is not reached: 1,999,999 is "1.99M". */
export function formatUsed(n: number): string {
  const step = n >= 1_000_000_000 ? 10_000_000 : n >= 1_000_000 ? 10_000 : n >= 1_000 ? 100 : 1;
  return formatTokens(Math.floor(n / step) * step);
}

/** "62%", as whole as the backend has it. */
export function formatPercent(percent: number): string {
  return percent > 999 ? ">999%" : `${percent}%`;
}

/** Tokens for table columns, always in millions so they line up: "0.88M". Zero stays "0". */
export function formatMillions(n: number): string {
  return n < 5_000 ? formatTokens(n) : `${(n / 1_000_000).toFixed(2)}M`;
}

/** A rough token estimate, with no more digits than it deserves: "60k", "0.6M", "3.1M". */
export function formatEstimate(n: number): string {
  if (n >= 450_000) return `${(n / 1_000_000).toFixed(1)}M`;
  return `${Math.max(1, Number((n / 1_000).toPrecision(2)))}k`;
}

/** "$0.03", "$12.40". */
export function formatUsd(n: number): string {
  return `$${n < 1 ? n.toFixed(4).replace(/0{1,2}$/, "") : n.toFixed(2)}`;
}

/** Time since `ms` in words, without "ago". Null when it is under a minute or too long ago to count. */
function elapsed(ms: number, now: number): { recent: boolean; words: string | null } {
  const s = Math.round((now - ms) / 1000);
  if (s < 45) return { recent: true, words: null };
  const m = Math.max(1, Math.round(s / 60));
  if (m < 60) return { recent: false, words: `${m} min` };
  const h = Math.round(m / 60);
  if (h < 24) return { recent: false, words: `${h} h` };
  const d = Math.round(h / 24);
  if (d < 14) return { recent: false, words: plural(d, "day") };
  const w = Math.round(d / 7);
  return { recent: false, words: w < 9 ? plural(w, "week") : null };
}

/** "1 day", "3 days". */
export function plural(n: number, word: string): string {
  return `${n} ${word}${n === 1 ? "" : "s"}`;
}

/** Short age for table columns: "now", "5 min", "3 h", "2 days", "3 weeks", or a date. */
export function formatAge(ms: number, now: number = Date.now()): string {
  const { recent, words } = elapsed(ms, now);
  return recent ? "now" : (words ?? new Date(ms).toLocaleDateString());
}

/** "just now", "5 min ago", "2 days ago", or a date. */
export function formatRelative(ms: number, now: number = Date.now()): string {
  const { recent, words } = elapsed(ms, now);
  if (recent) return "just now";
  return words ? `${words} ago` : new Date(ms).toLocaleDateString();
}

/** "14:41" for today, "3 Dec" for earlier days. */
export function formatWhen(ms: number, now: number = Date.now()): string {
  const d = new Date(ms);
  if (d.toDateString() === new Date(now).toDateString()) return formatClock(ms).slice(0, 5);
  return `${d.getDate()} ${d.toLocaleDateString("en", { month: "short" })}`;
}

/** "14:41" for today, "3 Dec, 14:41" for earlier days. For things that happen more than once a day. */
export function formatMoment(ms: number, now: number = Date.now()): string {
  const day = formatWhen(ms, now);
  const time = formatClock(ms).slice(0, 5);
  return day === time ? time : `${day}, ${time}`;
}

/** "14:41:07" for today, "3 Dec, 14:41:07" for earlier days. For things that happen more than once a minute. */
export function formatExact(ms: number, now: number = Date.now()): string {
  const today = new Date(ms).toDateString() === new Date(now).toDateString();
  return today ? formatClock(ms) : `${formatWhen(ms, now)}, ${formatClock(ms)}`;
}

/** How long something has been going: "45 s", "1 min 20 s", "1 h 5 min". */
export function formatDuration(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  if (s < 60) return `${s} s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m} min ${s % 60} s`;
  return `${Math.floor(m / 60)} h ${m % 60} min`;
}

/** "14:41:07". */
export function formatClock(ms: number): string {
  return new Date(ms).toTimeString().slice(0, 8);
}

/** Percentage 0–100 (can exceed 100), safe for a zero limit. */
export function percent(used: number, limit: number): number {
  if (limit <= 0) return 0;
  return (used / limit) * 100;
}

/** How long a file is, such as `2.4 kB`. */
export function formatBytes(bytes: number): string {
  if (bytes < 1_000) return `${bytes} B`;
  return bytes < 1_000_000 ? `${(bytes / 1_000).toFixed(1)} kB` : `${(bytes / 1_000_000).toFixed(1)} MB`;
}
