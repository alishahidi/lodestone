import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import type { Understood } from "@/bindings";
import { useBranches } from "@/stores/branches";
import { useUnderstood } from "@/stores/understood";
import { aProject, aTask, healthy } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { Ways } from "./Ways";

const { commands } = vi.hoisted(() => ({ commands: { requestUnderstand: vi.fn(), requestDo: vi.fn(), branchSuggest: vi.fn(), gitNow: vi.fn(), healthCheck: vi.fn() } }));
vi.mock("@/bindings", () => ({ commands, events: {} }));

const text = "Look at the login";
const asks: Understood = { kind: "fix", steps: [], place: "current", branch: null, gives: "The login works.", question: "What is wrong with it?" };
const tells: Understood = { kind: "report", steps: [{ step: "answer", words: "Say how the login works", quote: "Look at", branch: null }], place: "current", branch: null, gives: "An answer.", question: null };

beforeEach(() => {
  vi.resetAllMocks();
  useUnderstood.setState({ known: {} });
  useBranches.setState({ chosen: {}, named: {} });
  commands.healthCheck.mockResolvedValue(healthy);
  commands.branchSuggest.mockResolvedValue({ choice: { name: "main", base: "main", finish: "merge", is_new: false }, new: { name: "feat/login", base: "main", finish: "merge", is_new: true }, options: [] });
});

it("says what it understood, asks one question, and starts nothing before the click", async () => {
  commands.requestUnderstand.mockResolvedValueOnce(asks).mockResolvedValueOnce(tells);
  commands.requestDo.mockResolvedValue(aTask(1));
  renderWithProviders(<Ways project={{ ...aProject("p1", "w1", "billing-api"), trusted_at: 1 }} text={text} planLabel="Plan it" disabled={false} onPlan={vi.fn()} />);
  await userEvent.click(await screen.findByRole("button", { name: "Continue" }));
  expect(commands.requestUnderstand).toHaveBeenCalledWith("p1", text, "", null);
  await userEvent.type(await screen.findByLabelText("Your answer"), "Only tell me how it works");
  await userEvent.click(screen.getByRole("button", { name: "Answer" }));
  expect(commands.requestUnderstand).toHaveBeenLastCalledWith("p1", text, "Only tell me how it works", asks);
  expect(await screen.findByRole("heading", { name: "Only a report" })).toBeVisible();
  expect(commands.requestDo).not.toHaveBeenCalled();
  await userEvent.click(screen.getByRole("button", { name: "Get the answer" }));
  await waitFor(() => expect(commands.requestDo).toHaveBeenCalledTimes(1));
  expect(commands.requestDo.mock.calls[0]).toContain("answer");
});
