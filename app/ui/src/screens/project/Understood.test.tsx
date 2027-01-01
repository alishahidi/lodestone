import { screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import type { Understood } from "@/bindings";
import { aProject } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { UnderstoodCard } from "./Understood";

const { commands } = vi.hoisted(() => ({ commands: { gitNow: vi.fn() } }));
vi.mock("@/bindings", () => ({ commands, events: {} }));
beforeEach(() => void commands.gitNow.mockResolvedValue(null));

it("says that another project is read only when a merge reads it", () => {
  const says = (step: "answer" | "get", changes: boolean) => {
    const answer: Understood = { kind: "investigate", steps: [{ step, words: "Do it", quote: "do it", branch: "staging" }], place: "current", branch: null, gives: "", question: null, projects: [{ name: "billing-config", changes, why: "It has the settings." }] };
    const { unmount } = renderWithProviders(
      <UnderstoodCard project={aProject("p1", "w1", "billing-api")} answer={answer} isAsking={false} error={null} isStarted onCorrect={vi.fn()} prompt="" onPrompt={vi.fn()} merge={null} others={[]} onInto={vi.fn()} onWithout={vi.fn()}>{null}</UnderstoodCard>,
    );
    const words = screen.getByRole("list", { name: "Also used" }).textContent;
    unmount();
    return words;
  };
  expect(says("get", false)).toContain("Also reads billing-config: It has the settings.");
  expect(says("answer", false)).toContain("Named, but not read: billing-config. It has the settings.");
  expect(says("answer", true)).toContain("Not changed from here");
});
