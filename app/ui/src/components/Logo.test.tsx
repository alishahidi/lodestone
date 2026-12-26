import { act, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { followMotion } from "@/lib/motionChoice";
import { Logo } from "./Logo";
import { logoFrame } from "./logoFrame";

/** Opacity of each letter that is not the magnet, in reading order. */
function letters(): number[] {
  const paths = screen.getByRole("img", { name: "Lodestone" }).querySelectorAll("path[stroke]");
  return [...paths].map((p) => Number(p.getAttribute("opacity")));
}

function setReducedMotion(reduce: boolean) {
  vi.stubGlobal("matchMedia", (query: string) => ({ matches: reduce && query.includes("reduced-motion"), addEventListener: () => {}, removeEventListener: () => {} }));
}

describe("logoFrame", () => {
  it("is the magnet alone when closed and the whole word when open", () => {
    expect(logoFrame(0, true).letters.map((l) => l.opacity)).toEqual(Array(8).fill(0));
    expect(logoFrame(1, true).letters.map((l) => l.opacity)).toEqual(Array(8).fill(1));
  });

  it("draws the icon's stone as one block and the word's as two", () => {
    // The designer's 32 unit magnet: the stone's halves meet in the middle, at x = 16.
    expect(logoFrame(0, false).stone).toBe("M12 28h4.02v8h-4.02zM16 28h4v8h-4z");
    expect(logoFrame(1, false).stone).toBe("M134.1 30.5h5v5.5h-5zM148.1 30.5h5v5.5h-5z");
  });
});

describe("Logo", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["requestAnimationFrame", "cancelAnimationFrame", "performance"] });
    setReducedMotion(false);
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("opens from the magnet to the word", () => {
    const { rerender } = render(<Logo extended={false} />);
    expect(letters()).toEqual(Array(8).fill(0));
    rerender(<Logo extended />);
    act(() => vi.advanceTimersByTime(380));
    expect(letters()[0]).toBeGreaterThan(0);
    expect(letters()[7]).toBe(0);
    act(() => vi.advanceTimersByTime(500));
    expect(letters()).toEqual(Array(8).fill(1));
  });

  it("turns back half way instead of jumping", () => {
    const { rerender } = render(<Logo extended={false} />);
    rerender(<Logo extended />);
    act(() => vi.advanceTimersByTime(380));
    const halfway = letters()[0] ?? 0;
    rerender(<Logo extended={false} />);
    expect(letters()[0]).toBe(halfway);
    act(() => vi.advanceTimersByTime(500));
    expect(letters()).toEqual(Array(8).fill(0));
  });

  it("switches at once when the user turned motion off", () => {
    setReducedMotion(true);
    const stop = followMotion();
    const { rerender } = render(<Logo extended={false} />);
    rerender(<Logo extended />);
    act(() => vi.advanceTimersByTime(20)); // one frame
    expect(letters()).toEqual(Array(8).fill(1));
    stop();
    delete document.documentElement.dataset.motion;
  });
});
