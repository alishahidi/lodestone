import { describe, expect, it } from "vitest";
import { formatPercent, formatUsed, parseTokens, formatAge, formatDuration, formatEstimate, formatExact, formatMillions, formatMoment, formatRelative, formatTokens, formatUsd, formatWhen, percent } from "./format";

describe("format", () => {
  it("tokens", () => {
    expect(formatTokens(950)).toBe("950");
    expect(formatTokens(1200)).toBe("1.2k");
    expect(formatTokens(2000)).toBe("2k");
    expect(formatTokens(999_990)).toBe("1.00M");
    expect(formatTokens(3_400_000)).toBe("3.40M");
  });
  it("millions, for columns", () => {
    expect(formatMillions(880_000)).toBe("0.88M");
    expect(formatMillions(1_200)).toBe("1.2k");
    expect(formatMillions(0)).toBe("0");
  });
  it("estimates, no more exact than they are", () => {
    expect(formatEstimate(850)).toBe("1k");
    expect(formatEstimate(60_000)).toBe("60k");
    expect(formatEstimate(123_400)).toBe("120k");
    expect(formatEstimate(499_000)).toBe("0.5M");
    expect(formatEstimate(600_000)).toBe("0.6M");
    expect(formatEstimate(3_140_000)).toBe("3.1M");
  });
  it("usd", () => {
    expect(formatUsd(12.4)).toBe("$12.40");
    expect(formatUsd(0.0312)).toBe("$0.0312");
  });
  it("duration", () => {
    expect([-5, 45_900, 80_000, 3_900_000].map(formatDuration)).toEqual(["0 s", "45 s", "1 min 20 s", "1 h 5 min"]);
  });
  it("relative", () => {
    const now = 1_000_000_000;
    expect(formatRelative(now - 10_000, now)).toBe("just now");
    expect(formatRelative(now - 5 * 60_000, now)).toBe("5 min ago");
    expect(formatRelative(now - 3 * 3_600_000, now)).toBe("3 h ago");
    expect(formatRelative(now - 48 * 3_600_000, now)).toBe("2 days ago");
    expect(formatRelative(now - 21 * 24 * 3_600_000, now)).toBe("3 weeks ago");
  });
  it("age", () => {
    const now = 1_000_000_000;
    expect(formatAge(now, now)).toBe("now");
    expect(formatAge(now - 24 * 3_600_000, now)).toBe("1 day");
  });
  it("clock today, date before", () => {
    const now = new Date(2026, 11, 22, 15, 0).getTime();
    expect(formatWhen(new Date(2026, 11, 22, 9, 5).getTime(), now)).toBe("09:05");
    expect(formatWhen(new Date(2026, 11, 3, 9, 5).getTime(), now)).toBe("3 Dec");
    expect(formatMoment(new Date(2026, 11, 22, 9, 5).getTime(), now)).toBe("09:05");
    expect(formatMoment(new Date(2026, 11, 3, 9, 5).getTime(), now)).toBe("3 Dec, 09:05");
  });
  it("percent", () => {
    expect(percent(50, 200)).toBe(25);
    expect(percent(5, 0)).toBe(0);
  });
});

it("tells moments of one minute apart", () => {
  const now = new Date(2026, 11, 22, 15, 0).getTime();
  expect(formatExact(new Date(2026, 11, 22, 14, 41, 7).getTime(), now)).toBe("14:41:07");
  expect(formatExact(new Date(2026, 11, 3, 9, 5).getTime(), now)).toBe("3 Dec, 09:05:00");
});

describe("parseTokens", () => {
  it("reads what people type", () => {
    const typed = ["2M", " 400k ", "1.5 m", "2,000,000", "950", "0.5k"];
    expect(typed.map(parseTokens)).toEqual([2_000_000, 400_000, 1_500_000, 2_000_000, 950, 500]);
  });

  it("never rounds what was used up to the limit", () => {
    expect([1_999_999, 999_999, 5_999, 950, 2_000_000_000].map(formatUsed)).toEqual(["1.99M", "999.9k", "5.9k", "950", "2.00B"]);
    expect([62, 999, 25_000].map(formatPercent)).toEqual(["62%", "999%", ">999%"]);
    expect(parseTokens("9".repeat(400))).toBeNull();
    expect(parseTokens("1000000M")).toBe(1e12);
  });

  it("refuses what could mean something else", () => {
    // "1,5M" is one and a half million in some countries, never fifteen.
    const typed = ["", "0", "-2M", "1,5M", "2 000 000", "2MM", "lots", "1e6", "0.0001k"];
    expect(typed.map(parseTokens)).toEqual(typed.map(() => null));
  });
});
