import { clearMocks } from "@tauri-apps/api/mocks";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { commands } from "@/bindings";
import { installMockIpc } from "@/mock/ipc";
import { ContextMenu, contextMenu } from "./ContextMenu";

const open = vi.fn();
const show = () =>
  render(
    <>
      <p>Only words</p>
      <input aria-label="Name" defaultValue="Money and rounding" />
      <input aria-label="Fixed" defaultValue="Money" readOnly />
      <input aria-label="On" type="checkbox" />
      <ul>
        <li {...contextMenu("BIL-1", () => [{ label: "Open", onSelect: open }, { label: "Skip", why: "It works", onSelect: open }])}>
          <a href="#task">BIL-1</a>
        </li>
      </ul>
      <ContextMenu />
    </>,
  );
/** `false` when the menu of the webview does not come. */
const right = (at: Element) => fireEvent.contextMenu(at);
const entries = () => screen.getAllByRole("menuitem").map((i) => i.textContent);
const entry = (name: RegExp | string) => screen.findByRole("menuitem", { name });

beforeEach(() => {
  installMockIpc();
  open.mockClear();
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  clearMocks();
});

it("never shows the menu of the webview, and nothing where nothing can be done", () => {
  show();
  for (const at of [screen.getByText("Only words"), screen.getByLabelText("On"), document.body]) {
    expect(right(at)).toBe(false);
    expect(screen.queryByRole("menu")).toBeNull();
  }
});

it("a field has a menu for its text, which goes to the webview when the field has the keyboard again", async () => {
  const edit = vi.spyOn(commands, "textEdit").mockResolvedValue(null);
  show();
  const field = screen.getByLabelText<HTMLInputElement>("Name");
  field.focus();
  field.setSelectionRange(0, 0);
  right(field);
  expect(entries()).toEqual(["CutChoose some text first", "CopyChoose some text first", "Paste", "Select all"]);
  await userEvent.click(await entry("Select all"));
  await waitFor(() => expect(field.selectionEnd).toBe(field.value.length));
  edit.mockImplementation(async () => {
    expect(field).toHaveFocus();
    return null;
  });
  for (const [name, how] of [["Cut", "cut"], ["Copy", "copy"], ["Paste", "paste"]] as const) {
    right(field);
    await userEvent.click(await entry(name));
    await waitFor(() => expect(edit).toHaveBeenLastCalledWith(how));
  }
  right(screen.getByLabelText("Fixed"));
  expect(await entry(/^Paste/)).toHaveAttribute("aria-disabled", "true");
});

it("text that is chosen can be copied, and stays chosen", async () => {
  const copied: string[] = [];
  vi.spyOn(commands, "textEdit").mockImplementation(async () => (copied.push(String(getSelection())), null));
  show();
  const words = screen.getByText("Only words");
  getSelection()?.selectAllChildren(words);
  right(words);
  expect(entries()).toEqual(["Copy", "Select all"]);
  await userEvent.click(await entry("Copy"));
  await waitFor(() => expect(copied).toEqual(["Only words"]));
});

it.each([["{Shift>}{F10}{/Shift}"], ["{ContextMenu}"]])("a row has its own menu, also with %s", async (keys) => {
  show();
  const link = screen.getByRole("link", { name: "BIL-1" });
  link.focus();
  await userEvent.keyboard(keys);
  expect(await screen.findByRole("menu", { name: "BIL-1" })).toBeInTheDocument();
  // The webview tells about the key once more.
  right(document.activeElement!);
  expect(screen.getAllByRole("menu")).toHaveLength(1);
  await waitFor(() => expect(screen.getByRole("menuitem", { name: "Open" })).toHaveFocus());
  await userEvent.keyboard("{Enter}");
  await waitFor(() => expect(open).toHaveBeenCalledOnce());
  expect(link).toHaveFocus();
});
