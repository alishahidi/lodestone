import { clearMocks } from "@tauri-apps/api/mocks";
import { cleanup, configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it } from "vitest";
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
