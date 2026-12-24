import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { choose } from "@/test/pick";
import { Dialog } from "./Dialog";
import { Select, named } from "./Select";

const few = named(["main", "develop", "release/2.4", "release/2.5"]);
const many = named(Array.from({ length: 20 }, (_, i) => `feat/${i + 1}`));

function Show({ options = few, onChange }: { options?: typeof few; onChange?: (v: string) => void }) {
  const [value, setValue] = useState(options[0]!.value);
  return <Select aria-label="Branch" value={value} options={options} onChange={(v) => (setValue(v), onChange?.(v))} />;
}
const control = () => screen.getByRole("combobox", { name: "Branch" });
/** What a screen reader says is under the keyboard. */
const active = (el = control()) => document.getElementById(el.getAttribute("aria-activedescendant") ?? "")?.textContent;

describe("Select", () => {
  it("is moved through with the keyboard, and says where it is", async () => {
    const onChange = vi.fn();
    render(<Show onChange={onChange} />);
    await userEvent.tab();
    expect(control()).toHaveFocus();
    expect(control()).toHaveAttribute("aria-expanded", "false");
    await userEvent.keyboard("{ArrowDown}");
    expect(control()).toHaveAttribute("aria-expanded", "true");
    expect(active()).toBe("main");
    expect(screen.getByRole("option", { selected: true })).toHaveTextContent("main");
    await userEvent.keyboard("{End}");
    expect(active()).toBe("release/2.5");
    await userEvent.keyboard("{ArrowDown}{Home}{ArrowDown}");
    expect(active()).toBe("develop");
    // The same letter goes on to the next entry that begins with it.
    await userEvent.keyboard("r");
    expect(active()).toBe("release/2.4");
    await userEvent.keyboard("r");
    expect(active()).toBe("release/2.5");
    expect(onChange).not.toHaveBeenCalled();
    await userEvent.keyboard("{Enter}");
    expect(onChange).toHaveBeenCalledExactlyOnceWith("release/2.5");
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(control()).toHaveFocus();
    expect(control()).toHaveTextContent("release/2.5");
  });

  it("changes nothing with Escape, with a click beside it, and with the entry it has", async () => {
    const onChange = vi.fn();
    render(<Show onChange={onChange} />);
    await userEvent.click(control());
    await userEvent.keyboard("{ArrowDown}{Escape}");
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(control()).toHaveFocus();
    await userEvent.click(control());
    await userEvent.click(document.body);
    expect(screen.queryByRole("listbox")).toBeNull();
    await choose(control(), "main");
    expect(onChange).not.toHaveBeenCalled();
  });

  it("finds an entry of a long list by a part of its name", async () => {
    const onChange = vi.fn();
    render(<Show options={many} onChange={onChange} />);
    await userEvent.click(control());
    const box = screen.getByRole("combobox", { name: "Find" });
    expect(box).toHaveFocus();
    await userEvent.type(box, "/1");
    expect(screen.getAllByRole("option")).toHaveLength(11);
    await userEvent.type(box, "9");
    expect(active(box)).toBe("feat/19");
    await userEvent.type(box, "x");
    expect(screen.getByRole("status")).toHaveTextContent("Nothing has “/19x” in its name.");
    await userEvent.keyboard("{Backspace}{Enter}");
    expect(onChange).toHaveBeenCalledExactlyOnceWith("feat/19");
  });

  it("closes alone with Escape inside a dialog", async () => {
    const close = vi.fn();
    render(<Dialog open title="New branch" onOpenChange={close}><Show /></Dialog>);
    const dialog = within(screen.getByRole("dialog"));
    await userEvent.click(dialog.getByRole("combobox"));
    expect(dialog.getByRole("listbox")).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(close).not.toHaveBeenCalled();
    await userEvent.keyboard("{Escape}");
    expect(close).toHaveBeenCalledOnce();
  });
});
