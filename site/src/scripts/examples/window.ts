import { windowTask } from "../../content/examples";
import { find, findAll, findParts, press } from "../dom";
import { clamp } from "../numbers";

type Theme = "light" | "dark";

/** Buttons of which one is chosen, by the value of their data attribute. */
function choice(name: string, onChoose: (value: string) => void): (value: string) => void {
  const buttons = findAll(`[data-choice="${name}"] button`);
  const choose = (value: string) => {
    press(
      buttons,
      buttons.find((button) => button.dataset["value"] === value),
    );
    onChoose(value);
  };
  for (const button of buttons) {
    button.addEventListener("click", () => {
      choose(button.dataset["value"] ?? "");
    });
  }
  return choose;
}

/** The command palette of the example. */
function startPalette(app: HTMLElement, useTheme: (theme: Theme) => void): void {
  const parts = findParts(app, {
    palette: "[data-palette]",
    scrim: "[data-palette-scrim]",
    none: "[data-palette-none]",
  });
  const input = find<HTMLInputElement>("[data-palette-input]", app);
  // One in the sidebar, and one where there is no sidebar.
  const buttons = findAll("[data-palette-button]", app);
  const [inSidebar] = buttons;
  if (!parts || !input || !inSidebar) return;
  const { palette, scrim, none } = parts;
  const entries = findAll("[data-palette-entry]", palette);
  let at = 0;

  const fitting = () => entries.filter((entry) => !entry.hidden);
  const mark = () => {
    const shown = fitting();
    at = clamp(at, 0, Math.max(0, shown.length - 1));
    for (const entry of entries) entry.classList.toggle("at", entry === shown[at]);
    shown[at]?.scrollIntoView({ block: "nearest", inline: "nearest" });
    none.hidden = shown.length > 0;
  };
  const filter = () => {
    const words = input.value.trim().toLowerCase();
    for (const entry of entries) entry.hidden = !entry.textContent.toLowerCase().includes(words);
    at = 0;
    mark();
  };
  const show = (isOpen: boolean) => {
    palette.hidden = scrim.hidden = !isOpen;
    for (const button of buttons) button.setAttribute("aria-expanded", String(isOpen));
  };
  const open = () => {
    const place = scrollY;
    show(true);
    input.value = "";
    filter();
    input.focus({ preventScroll: true });
    scrollTo({ top: place, behavior: "instant" });
  };
  const close = () => {
    show(false);
    (buttons.find((button) => button.offsetParent !== null) ?? inSidebar).focus({ preventScroll: true });
  };
  const toggle = () => {
    if (palette.hidden) open();
    else close();
  };
  for (const button of buttons) button.addEventListener("click", toggle);
  scrim.addEventListener("click", close);
  input.addEventListener("input", filter);
  app.addEventListener("keydown", (event) => {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
      event.preventDefault();
      toggle();
      return;
    }
    if (palette.hidden) return;
    if (event.key === "Escape") close();
    else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      at += event.key === "ArrowDown" ? 1 : -1;
      mark();
    } else if (event.key === "Enter" && event.target === input) {
      if (fitting()[at]?.dataset["paletteEntry"] === "theme") useTheme("light");
      close();
    }
  });
  palette.addEventListener("focusout", ({ relatedTarget }) => {
    if (relatedTarget instanceof Node && !palette.contains(relatedTarget)) show(false);
  });
}

/** The whole window: its theme, the size of its text, the direction of what is written, and the palette. */
export function startWindow(): void {
  const app = find("[data-window]");
  const task = app && find("[data-window-task]", app);
  if (!task) return;
  const useTheme = choice("theme", (theme) => {
    app.classList.toggle("light", theme === "light");
    app.classList.toggle("dark", theme === "dark");
  });
  choice("size", (size) => {
    app.style.setProperty("--zoom", size);
  });
  choice("direction", (direction) => {
    const isRtl = direction === "rtl";
    const text = find("[data-window-task-text]", task);
    if (text) text.textContent = isRtl ? windowTask.rtl : windowTask.ltr;
    task.dir = isRtl ? "rtl" : "ltr";
    if (isRtl) task.lang = "fa";
    else task.removeAttribute("lang");
  });
  startPalette(app, useTheme);
}
