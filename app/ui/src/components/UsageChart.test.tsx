import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { aBudget } from "@/test/data";
import { axisSteps, shownLimit, UsageChart } from "./UsageChart";

const chart = aBudget().by_model;

describe("the scale", () => {
  it("has round steps up to the highest value", () => {
    expect(axisSteps(2_000_000)).toEqual([0, 500_000, 1_000_000, 1_500_000, 2_000_000]);
    expect(axisSteps(100_000)).toEqual([0, 20_000, 40_000, 60_000, 80_000, 100_000]);
    expect(axisSteps(0)).toEqual([0]);
    expect(axisSteps(3)).toEqual([0, 1, 2, 3]);
    for (const max of [1, 7, 99, 101, 450, 1_499, 12_345, 999_999, 7_654_321]) {
      const steps = axisSteps(max);
      expect(steps.length, String(max)).toBeLessThanOrEqual(8);
      expect(steps.at(-1)).toBeLessThanOrEqual(max);
    }
  });

  it("leaves out a limit that would press the bars flat", () => {
    expect(shownLimit(400, 100)).toBe(400);
    expect(shownLimit(401, 100)).toBeUndefined();
    expect(shownLimit(undefined, 100)).toBeUndefined();
  });
});

describe("UsageChart", () => {
  it("says what was used on the day that is looked at", async () => {
    render(<UsageChart title="Tokens per day" chart={chart} limit={{ tokens: 200_000, label: "Daily budget 200k" }} />);
    expect(screen.getByText("100k tokens")).toBeInTheDocument();
    expect(screen.getByText("sonnet 70k, haiku 30k")).toBeInTheDocument();
    expect(screen.getByText("Daily budget 200k")).toBeInTheDocument();
    const [before, today] = screen.getAllByRole("button", { name: /tokens/ });
    // One stop for the Tab key.
    expect([before?.tabIndex, today?.tabIndex]).toEqual([-1, 0]);
    today?.focus();
    await userEvent.keyboard("{ArrowLeft}");
    expect(before).toHaveFocus();
    expect(screen.getByText("Mon 21")).toBeInTheDocument();
    expect(screen.getByText("0 tokens")).toBeInTheDocument();
  });

  it("draws each part in its own colour, whatever else is there", () => {
    const { container } = render(<UsageChart title="Tokens per day" chart={chart} />);
    const styles = [...container.querySelectorAll(".daycol i")].map((i) => i.getAttribute("style"));
    expect(styles[0]).toContain("var(--c1)");
    expect(styles[1]).toContain("var(--c3)");
  });

  it("is also a table, the latest day first", async () => {
    render(<UsageChart title="Tokens per day" chart={chart} />);
    await userEvent.click(screen.getByRole("button", { name: "Show table" }));
    const rows = within(screen.getByRole("table", { name: "Tokens per day" })).getAllByRole("row");
    expect(rows.map((r) => r.textContent)).toEqual(["DaysonnethaikuTotal", "Tue 2270k30k100k", "Mon 21000"]);
  });

  it("says that nothing was used", () => {
    render(<UsageChart title="Tokens per day" chart={{ series: [], days: chart.days }} />);
    expect(screen.getByText("Nothing was used in these days.")).toBeInTheDocument();
  });
});
