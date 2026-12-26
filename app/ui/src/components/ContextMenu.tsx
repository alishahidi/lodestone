import * as M from "@radix-ui/react-dropdown-menu";
import { useEffect, type MouseEvent as ReactMouseEvent } from "react";
import { toast } from "sonner";
import { create } from "zustand";
import { commands, type TextEdit } from "@/bindings";
import { errorMessage } from "@/lib/errors";
import { MenuList, type MenuItem } from "./Menu";

interface Shown {
  label: string;
  items: MenuItem[];
  /** Where it opens, in pixels of the window. */
  x: number;
  y: number;
  /** Puts the keyboard and the chosen text back as they were. */
  back: () => void;
}

/** The one menu of the right mouse button. */
const useShown = create<{ isOpen: boolean; shown: Shown | null }>()(() => ({ isOpen: false, shown: null }));

/** The Menu key tells the page about it twice in some webviews. The second time changes nothing. */
const show = (shown: Shown) => {
  if (shown.items.length > 0 && !useShown.getState().isOpen) useShown.setState({ isOpen: true, shown });
};

/** Fields in which nobody writes. */
const NO_TEXT = ["button", "checkbox", "color", "file", "radio", "range", "reset", "submit"];

const fieldAt = (at: Element) => {
  const field = at.closest<HTMLInputElement | HTMLTextAreaElement>("input, textarea");
  return field && !field.disabled && !NO_TEXT.includes(field.type) ? field : null;
};

/** The chosen text of the page, when `at` is in it. */
function chosenAt(at: Element): Range | null {
  const chosen = getSelection();
  if (!chosen || chosen.isCollapsed || chosen.rangeCount === 0 || !chosen.toString().trim()) return null;
  const range = chosen.getRangeAt(0);
  return range.intersectsNode(at) ? range.cloneRange() : null;
}

const edit = (label: string, how: TextEdit, icon: MenuItem["icon"], why?: string | false): MenuItem => ({
  label, icon, why: why || null, onSelect: () => void commands.textEdit(how).catch((e: unknown) => toast.error(errorMessage(e))),
});

/** What can be done with the text at a place. Nothing when there is none that somebody writes or has chosen. */
function textMenu(at: Element): Pick<Shown, "label" | "items" | "back"> | null {
  const field = fieldAt(at);
  if (field) {
    // A field for a number does not say what is chosen in it.
    const isEmpty = field.selectionStart !== null && field.selectionStart === field.selectionEnd;
    const none = isEmpty && "Choose some text first";
    const fixed = field.readOnly && "This text cannot be changed";
    return {
      label: "Text",
      back: () => field.focus({ preventScroll: true }),
      items: [
        edit("Cut", "cut", "cut", fixed || none),
        edit("Copy", "copy", "copy", none),
        edit("Paste", "paste", "paste", fixed),
        { label: "Select all", icon: "select", onSelect: () => field.select() },
      ],
    };
  }
  const range = chosenAt(at);
  if (!range) return null;
  const before = document.activeElement;
  const choose = (run: (chosen: Selection) => void) => {
    const chosen = getSelection();
    if (chosen) run(chosen);
  };
  return {
    label: "Text",
    back: () => {
      if (before instanceof HTMLElement && before !== document.body) before.focus({ preventScroll: true });
      choose((chosen) => (chosen.removeAllRanges(), chosen.addRange(range)));
    },
    items: [
      edit("Copy", "copy", "copy"),
      { label: "Select all", icon: "select", onSelect: () => choose((chosen) => chosen.selectAllChildren(at.closest('[role="dialog"], pre, main') ?? document.body)) },
    ],
  };
}

/**
 * Gives an element its own menu for the right mouse button, the Menu key and Shift+F10. The items are asked for when it opens.
 * On a text that is chosen the menu for texts comes instead.
 */
export const contextMenu = (label: string, items: () => MenuItem[]) => ({
  onContextMenu: (e: ReactMouseEvent<HTMLElement>) => {
    if (e.defaultPrevented || !(e.target instanceof Element) || textMenu(e.target)) return;
    e.preventDefault();
    const own = e.currentTarget;
    // A link in WebKit does not take the keyboard when it is clicked.
    const holder = own.matches("a, button") ? own : own.querySelector<HTMLElement>("a, button");
    show({ label, items: items(), x: e.clientX, y: e.clientY, back: () => holder?.focus({ preventScroll: true }) });
  },
});

/** The menu key of a keyboard, as a click of the right button on what has the keyboard. */
function onKey(e: KeyboardEvent) {
  if (e.key !== "ContextMenu" && !(e.key === "F10" && e.shiftKey)) return;
  e.preventDefault();
  const at = document.activeElement;
  if (!at || at === document.body || useShown.getState().isOpen) return;
  const { left, bottom, height } = at.getBoundingClientRect();
  // In a large text field the menu stays near its top.
  const y = bottom - Math.max(0, height - 48);
  at.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: left + 8, clientY: y }));
}

/** Nobody sees the menu of the webview, with "Reload" and "Back". */
function onMenu(e: MouseEvent) {
  if (e.defaultPrevented) return;
  e.preventDefault();
  const text = e.target instanceof Element && textMenu(e.target);
  if (text) show({ ...text, x: e.clientX, y: e.clientY });
}

/** Shows the menu of the right mouse button wherever it is asked for. Mount it once. */
export function ContextMenu() {
  const { isOpen, shown } = useShown();
  useEffect(() => {
    document.addEventListener("contextmenu", onMenu);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("contextmenu", onMenu);
      document.removeEventListener("keydown", onKey);
      useShown.setState({ isOpen: false, shown: null });
    };
  }, []);
  // Always there: only so does it know that a key opened it, and puts the keyboard on the first entry.
  return (
    <M.Root open={isOpen} onOpenChange={(to) => !to && useShown.setState({ isOpen: false })}>
      {/* The menu has its name from here. */}
      <M.Trigger asChild>
        <span aria-hidden aria-label={shown?.label} className="pointer-events-none fixed size-0" style={{ left: shown?.x, top: shown?.y }} />
      </M.Trigger>
      <MenuList
        label={shown?.label ?? ""}
        items={shown?.items ?? []}
        align="start"
        onClosed={(e, run) => {
          e.preventDefault();
          shown?.back();
          run?.();
        }}
      />
    </M.Root>
  );
}
