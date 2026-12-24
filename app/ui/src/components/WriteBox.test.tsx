import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { expect, it, vi } from "vitest";
import { WriteBox } from "./WriteBox";

function Box({ send, enterSends }: { send: () => void; enterSends?: boolean }) {
  const [text, setText] = useState("");
  return (
    <WriteBox aria-label="Words" value={text} onChange={setText} limit={10} enterSends={enterSends} error={text === "bad" ? "Not this." : null}>
      <button data-send onClick={send}>
        Send
      </button>
    </WriteBox>
  );
}

it("sends with Ctrl+Enter, counts near its limit and shows an error", async () => {
  const send = vi.fn();
  render(<Box send={send} />);
  const box = screen.getByLabelText("Words");
  await userEvent.type(box, "bad");
  expect(screen.getByRole("alert")).toHaveTextContent("Not this.");
  expect(box).toHaveAttribute("aria-invalid", "true");
  await userEvent.type(box, "{Enter}more");
  expect([send.mock.calls.length, (box as HTMLTextAreaElement).value]).toEqual([0, "bad\nmore"]);
  expect(screen.getByRole("status")).toHaveTextContent("8 of 10 characters");
  await userEvent.type(box, "{Control>}{Enter}{/Control}");
  expect(send).toHaveBeenCalledOnce();
});

it("sends a short message with Enter too", async () => {
  const send = vi.fn();
  render(<Box send={send} enterSends />);
  await userEvent.type(screen.getByLabelText("Words"), "a{Shift>}{Enter}{/Shift}b{Enter}");
  expect(send).toHaveBeenCalledOnce();
  expect(screen.getByLabelText("Words")).toHaveValue("a\nb");
});
