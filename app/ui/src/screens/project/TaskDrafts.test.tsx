import { clearMocks } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, configure, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { commands } from "@/bindings";
import { installMockIpc } from "@/mock/ipc";
import { usePlanning } from "@/stores/planning";
import { renderWithProviders } from "@/test/render";
import { Overview } from "./Overview";

const title = "Show who changed an invoice";
const button = (name: string | RegExp) => screen.findByRole("button", { name });
const web = async () => (await commands.projectList("ws0001")).find((p) => p.project.name === "web-app")!.project;

configure({ asyncUtilTimeout: 4000 });
beforeEach(() => {
  installMockIpc();
  usePlanning.setState({ texts: {} });
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  clearMocks();
});

it("puts work from the Inbox into the request, below what is typed, and only once", async () => {
  const project = await web();
  renderWithProviders(<Overview project={project} />);
  const box = await screen.findByRole("textbox");
  await userEvent.type(box, "Typed before");
  await userEvent.click(await button(`Plan ${title}`));
  const wanted = `Typed before\n\n${title}\n\nSupport asks for it every week.\n\nDone when:\n- The invoice page names the person and the time`;
  expect(box).toHaveValue(wanted);
  expect(box).toHaveFocus();
  await userEvent.click(await button(`Plan ${title}`));
  expect(box).toHaveValue(wanted);
});

it("deletes a draft after a second click", async () => {
  const project = await web();
  renderWithProviders(<Overview project={project} />);
  await userEvent.click(await button(`Delete ${title}`));
  expect(await commands.inboxTaskDrafts(project.id)).toHaveLength(1);
  await userEvent.click(await button(`Delete ${title}: Delete it now`));
  await waitFor(() => expect(screen.queryByText("From the Inbox")).not.toBeInTheDocument());
  expect(await commands.inboxTaskDrafts(project.id)).toEqual([]);
});

it("can plan two drafts with one title", async () => {
  const project = await web();
  const [one] = await commands.inboxTaskDrafts(project.id);
  if (!one) throw new Error("the example is there");
  vi.spyOn(commands, "inboxTaskDrafts").mockResolvedValue([one, { ...one, id: "td2", description: "Also for refunds." }]);
  renderWithProviders(<Overview project={project} />);
  const [first, second] = await screen.findAllByRole("button", { name: `Plan ${title}` });
  if (first) await userEvent.click(first);
  expect(first).toHaveTextContent("In your request");
  expect(second).toHaveTextContent("Plan it");
  if (second) await userEvent.click(second);
  expect(screen.getByRole<HTMLTextAreaElement>("textbox").value).toContain("Also for refunds.");
});

it("says when the drafts could not be loaded again", async () => {
  const project = await web();
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <MemoryRouter>
        <Overview project={project} />
      </MemoryRouter>
    </QueryClientProvider>,
  );
  await screen.findByText("From the Inbox");
  vi.spyOn(commands, "inboxTaskDrafts").mockRejectedValue({ code: "storage", message: "The database is locked.", details: null });
  await client.invalidateQueries({ queryKey: ["task-drafts"] });
  expect(await screen.findByText(/The database is locked/)).toBeInTheDocument();
  expect(screen.getByText(title)).toBeInTheDocument();
});
