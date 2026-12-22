/** 1234 → "1.2k", 3_400_000 → "3.4M". */
export function formatTokens(n: number): string {
  const abs = Math.abs(n);
  if (abs >= 1_000_000) return `${trim(n / 1_000_000)}M`;
  if (abs >= 1_000) return `${trim(n / 1_000)}k`;
  return String(Math.round(n));
}

function trim(x: number): string {
  return x.toFixed(1).replace(/\.0$/, "");
}

/** "$0.03", "$12.40". */
export function formatUsd(n: number): string {
  return `$${n < 1 ? n.toFixed(4).replace(/0{1,2}$/, "") : n.toFixed(2)}`;
}

/** "just now", "5 min ago", "3 h ago", "2 d ago", or a date. */
export function formatRelative(ms: number, now: number = Date.now()): string {
  const s = Math.round((now - ms) / 1000);
  if (s < 45) return "just now";
  const m = Math.round(s / 60);
  if (m < 60) return `${m} min ago`;
  const h = Math.round(m / 60);
  if (h < 24) return `${h} h ago`;
  const d = Math.round(h / 24);
  if (d < 7) return `${d} d ago`;
  return new Date(ms).toLocaleDateString();
}

/** Percentage 0–100 (can exceed 100), safe for a zero limit. */
export function percent(used: number, limit: number): number {
  if (limit <= 0) return 0;
  return (used / limit) * 100;
}
