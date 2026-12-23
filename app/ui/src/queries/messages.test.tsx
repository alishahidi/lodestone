import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks } from "@tauri-apps/api/mocks";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { commands, events } from "@/bindings";
import { installMockIpc } from "@/mock/ipc";
import { useFollowWork } from "./hooks";
import { useLinks } from "./links";
import { useMessages } from "./messages";

const WS = "ws0001";
function Shown() {
  useFollowWork();
  const [messages, links] = [useMessages(WS).data, useLinks(WS).data];
  return <p>{messages && links ? "here" : "loading"}</p>;
}
const show = () => render(<QueryClientProvider client={new QueryClient()}><Shown /></QueryClientProvider>);

beforeEach(() => installMockIpc());
afterEach(async () => {
  cleanup();
  // It stops listening a moment later, which needs the stand-in.
  await new Promise((done) => setTimeout(done));
  vi.useRealTimers();
  vi.restoreAllMocks();
  clearMocks();
});

it("reads messages and links again when the work of a project changed", async () => {
  const [messages, links] = [vi.spyOn(commands, "messageList"), vi.spyOn(commands, "linkList")];
  show();
  await screen.findByText("here");
  messages.mockClear();
  links.mockClear();
  await events.workChanged.emit({ project_id: "p" });
  await waitFor(() => expect(messages).toHaveBeenCalled());
  expect(links).toHaveBeenCalled();
});

it("looks for new messages while tasks run: a session writes one without a word to the screens", async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  const messages = vi.spyOn(commands, "messageList");
  show();
  await screen.findByText("here");
  messages.mockClear();
  await vi.advanceTimersByTimeAsync(6000);
  expect(messages).toHaveBeenCalled();
});
