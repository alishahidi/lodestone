import { clearMocks } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes } from "react-router";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { commands, type Project } from "@/bindings";
import { installMockIpc } from "@/mock/ipc";
import { LibraryScreen } from "./LibraryScreen";
import { OfferRulesAbove } from "./RulesAbove";

const WS = "ws0001";
let project: Project;
const show = () =>
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <MemoryRouter initialEntries={["/p"]}>
        <Routes>
          <Route path="/p" element={<OfferRulesAbove project={project} />} />
          <Route path="/w/:ws/library/:tab?" element={<LibraryScreen />} />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  );
const button = (name: string | RegExp) => screen.findByRole("button", { name });
const offer = () => screen.queryByRole("region", { name: "Rules above this project" });

beforeEach(async () => {
  installMockIpc();
  localStorage.clear();
  project = await commands.projectCreate({ workspace_id: WS, name: "rates", root_path: "/home/you/code/acme/rates", stack_hint: "" });
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  clearMocks();
});

it("shows the rules above a new project, and takes them only when the user says so", async () => {
  const take = vi.spyOn(commands, "libraryTake");
  show();
  expect(await screen.findByText(/~\/code\/acme, has .*2 rules/)).toBeInTheDocument();
  await userEvent.click(await button("Look at them"));
  // The review that every folder has.
  const chosen = await button(/^Add \d/);
  expect(take).not.toHaveBeenCalled();
  await userEvent.click(chosen);
  await waitFor(() => expect(take).toHaveBeenCalledOnce());
  // From now on it is found among the packs, and not offered again.
  expect(await button("Update from /home/you/code/acme")).toBeInTheDocument();
  cleanup();
  show();
  await waitFor(async () => expect(await commands.librarySources(WS)).not.toHaveLength(0));
  await new Promise((done) => setTimeout(done, 50));
  expect(offer()).toBeNull();
});

it("does not ask again after a no, and can still be found", async () => {
  show();
  await userEvent.click(await button("Not now"));
  expect(offer()).toBeNull();
  cleanup();
  show();
  await new Promise((done) => setTimeout(done, 50));
  expect(offer()).toBeNull();
  expect(await commands.libraryRulesAbove(WS)).toHaveLength(1);
});
