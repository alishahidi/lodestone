import { describe, expect, it } from "vitest";
import { formatRelative, formatTokens, formatUsd, percent } from "./format";

describe("format", () => {
  it("tokens", () => {
    expect(formatTokens(950)).toBe("950");
    expect(formatTokens(1200)).toBe("1.2k");
    expect(formatTokens(2000)).toBe("2k");
    expect(formatTokens(3_400_000)).toBe("3.4M");
  });
  it("usd", () => {
    expect(formatUsd(12.4)).toBe("$12.40");
    expect(formatUsd(0.0312)).toBe("$0.0312");
  });
  it("relative", () => {
    const now = 1_000_000_000;
    expect(formatRelative(now - 10_000, now)).toBe("just now");
    expect(formatRelative(now - 5 * 60_000, now)).toBe("5 min ago");
    expect(formatRelative(now - 3 * 3_600_000, now)).toBe("3 h ago");
  });
  it("percent", () => {
    expect(percent(50, 200)).toBe(25);
    expect(percent(5, 0)).toBe(0);
  });
});
