import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { SegmentedBar } from "./SegmentedBar";

describe("SegmentedBar", () => {
  it("caps the segment count and reports the percentage", () => {
    const { container } = render(<SegmentedBar done={14} total={31} label="Progress" />);
    expect(screen.getByRole("progressbar", { name: "Progress" })).toHaveAttribute("aria-valuenow", "45");
    expect(container.querySelectorAll("span")).toHaveLength(24);
  });

  it("shows one empty segment for a project without tasks", () => {
    const { container } = render(<SegmentedBar done={0} total={0} label="Empty" />);
    expect(screen.getByRole("progressbar")).toHaveAttribute("aria-valuenow", "0");
    expect(container.querySelectorAll("span")).toHaveLength(1);
  });
});
