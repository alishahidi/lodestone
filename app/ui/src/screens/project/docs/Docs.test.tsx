import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { HashRouter } from "react-router";
import { afterEach, expect, it, vi } from "vitest";
import { commands, type DocText, type Project } from "@/bindings";
import { Docs } from "./Docs";

afterEach(() => {
  vi.restoreAllMocks();
  window.location.hash = "";
});

/** Clicks "Rules for documents" in a project without them, and gives the end of the save. */
async function askForRules() {
  window.location.hash = "/p/p1/docs";
  let saved: (doc: DocText) => void = () => {};
  vi.spyOn(commands, "docList").mockResolvedValue([]);
  vi.spyOn(commands, "docRead").mockRejectedValue({ code: "not_found", message: "Not there.", details: null });
  vi.spyOn(commands, "docSave").mockReturnValue(new Promise((done) => (saved = done)));
  render(
    <QueryClientProvider client={new QueryClient()}>
      <HashRouter><Docs project={{ id: "p1", name: "billing-api" } as Project} /></HashRouter>
    </QueryClientProvider>,
  );
  fireEvent.click(await screen.findByRole("button", { name: "Rules for documents" }));
  await vi.waitFor(() => expect(commands.docSave).toHaveBeenCalled());
  return () => act(async () => saved({ path: ".lodestone/docs/style.md", text: "# Rules", stamp: "s1" } as DocText));
}

it("opens the rules for documents when they are written", async () => {
  await (await askForRules())();
  await vi.waitFor(() => expect(window.location.hash).toContain("doc="));
});

it("never brings the user back who went elsewhere while the rules were written", async () => {
  const saved = await askForRules();
  // The address is a new one already, and the old page still stands there for a moment.
  window.history.pushState(null, "", "#/p/p1");
  await saved();
  await act(() => new Promise((done) => setTimeout(done, 20)));
  expect(window.location.hash).toBe("#/p/p1");
});

it("says once what is missing before documents can be made", async () => {
  vi.spyOn(commands, "docList").mockResolvedValue([]);
  vi.spyOn(commands, "docRead").mockRejectedValue({ code: "not_found", message: "Not there.", details: null });
  window.location.hash = "/p/p1/docs";
  render(
    <QueryClientProvider client={new QueryClient()}>
      <HashRouter><Docs project={{ id: "p1", name: "billing-api" } as Project} /></HashRouter>
    </QueryClientProvider>,
  );
  fireEvent.click((await screen.findAllByRole("button", { name: /New documents/ }))[0]!);
  expect(await screen.findAllByText(/^Write a title first/)).toHaveLength(1);
  for (const name of ["Let Claude Code write it", "Make it empty"]) {
    expect(screen.getByRole("button", { name })).toHaveAccessibleDescription("Write a title first.");
  }
});
