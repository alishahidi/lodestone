import { clearMocks } from "@tauri-apps/api/mocks";
import { cleanup, configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { commands, tauriEvents, type Workspace } from "@/bindings";
import { installMockIpc } from "@/mock/ipc";
import { choose } from "@/test/pick";
import { renderWithProviders } from "@/test/render";
import { ImportSetup } from "./ImportSetup";

const show = (workspaces: Workspace[]) => {
  const onDone = vi.fn();
  renderWithProviders(<ImportSetup workspaces={workspaces} onBack={vi.fn()} onDone={onDone} />);
  return onDone;
};
const button = (name: string | RegExp) => screen.findByRole("button", { name });

configure({ asyncUtilTimeout: 4000 });
beforeEach(() => installMockIpc());
afterEach(async () => {
  // It stops listening a moment later, which needs the stand-in.
  cleanup();
  await new Promise((done) => setTimeout(done));
  vi.restoreAllMocks();
  clearMocks();
});

it("makes the first workspace with what is chosen", async () => {
  const onDone = show([]);
  await userEvent.click(await button("Choose folder"));
  expect(await screen.findByRole("heading", { name: "new-project" })).toHaveFocus();
  expect(screen.queryByLabelText("Into the library of")).not.toBeInTheDocument();
  await userEvent.click(await button("Add 5 items"));
  expect(screen.getByRole("alert")).toHaveTextContent("Give the new workspace a name.");
  await userEvent.type(screen.getByLabelText("Name of the new workspace"), "Billing");
  await userEvent.click(await button("Add 5 items"));
  await waitFor(() => expect(onDone).toHaveBeenCalledOnce());
  const made = (await commands.workspaceList()).find((w) => w.name === "Billing");
  expect(onDone).toHaveBeenCalledWith(made?.id);
  const names = (await commands.libraryItems(made?.id ?? "")).map((i) => i.name);
  expect(names).toContain("Error messages");
  expect(names).not.toContain("Deploy");
});

it("compares with the library that is chosen, and keeps the keyboard there", async () => {
  const onDone = show(await commands.workspaceList());
  await userEvent.click(await button("Choose folder"));
  // The first workspace has another rule of this name.
  expect(await screen.findByRole("checkbox", { name: "Take Tests" })).not.toBeChecked();
  const into = screen.getByLabelText("Into the library of");
  await choose(into, "A new workspace");
  await waitFor(() => expect(screen.getByRole("checkbox", { name: "Take Tests" })).toBeChecked());
  expect(screen.getByLabelText("Into the library of")).toHaveFocus();
  await choose(screen.getByLabelText("Into the library of"), "Acme Platform");
  await waitFor(() => expect(screen.getByRole("checkbox", { name: "Take Tests" })).not.toBeChecked());
  await userEvent.click(await button("Add 4 items"));
  await waitFor(() => expect(onDone).toHaveBeenCalledWith("ws0001"));
});

it("reads a folder that is dropped on the window, and says when that does not work", async () => {
  show([]);
  await screen.findByRole("heading", { name: "Bring an existing setup?" });
  const drop = (path: string) => tauriEvents.dragDrop.emit({ paths: [path], position: { x: 1, y: 1 } });
  await drop("/home/you/nowhere");
  expect(await screen.findByRole("alert")).toHaveTextContent("There is no folder /home/you/nowhere.");
  await drop("/home/you/old-setup");
  expect(await screen.findByRole("heading", { name: "old-setup" })).toBeInTheDocument();
  await userEvent.click(await button("Back"));
  expect(await screen.findByRole("heading", { name: "Bring an existing setup?" })).toHaveFocus();
});
