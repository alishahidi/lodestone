import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { expect, it, vi } from "vitest";
import { Button } from "./Button";

function Save({ work }: { work: () => Promise<void> }) {
  const [busy, setBusy] = useState(false);
  return <Button busy={busy} onClick={() => (setBusy(true), void work().finally(() => setBusy(false)))}>Save</Button>;
}

it("cannot be pressed twice, by a double click, by the keyboard, or while it works", async () => {
  let end = () => {};
  const work = vi.fn(() => new Promise<void>((resolve) => (end = resolve)));
  render(<Save work={work} />);
  const button = screen.getByRole("button", { name: "Save" });
  await userEvent.dblClick(button);
  await userEvent.click(button);
  button.focus();
  await userEvent.keyboard("{Enter} ");
  expect(work).toHaveBeenCalledOnce();
  // It says so, keeps its word and the keyboard, and shows a sign when it takes a while.
  expect(button).toHaveAttribute("aria-disabled", "true");
  expect(button).toHaveFocus();
  await waitFor(() => expect(button).toHaveAttribute("aria-busy", "true"));
  expect(button).toHaveTextContent("Save");
  await act(async () => end());
  expect(button).not.toHaveAttribute("aria-busy");
  // The second half of a double click that comes after a quick answer.
  fireEvent.click(button, { detail: 2 });
  expect(work).toHaveBeenCalledOnce();
  await userEvent.click(button);
  expect(work).toHaveBeenCalledTimes(2);
});
