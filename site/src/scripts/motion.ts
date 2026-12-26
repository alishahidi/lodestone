import { find } from "./dom";

const KEPT = "lodestone-still";
const system = matchMedia("(prefers-reduced-motion: reduce)");
const listeners = new Set<() => void>();

/** What the visitor chose with the button. Without a choice the system decides. */
type Choice = "still" | "moving" | null;
let choice: Choice = null;

/** The system asks for less motion, and the visitor did not ask for it here: everything is shown at its end. */
export const isCalm = (): boolean => system.matches && choice !== "moving";

/** Nothing moves by itself: the system asks for it, or the visitor pressed "Stop motion". */
export const isStill = (): boolean => isCalm() || choice === "still";

/** Calls back when motion is stopped, started, or no longer wanted by the system. */
export function onMotionChange(listener: () => void): void {
  listeners.add(listener);
}

function recall(): Choice {
  try {
    const kept = localStorage.getItem(KEPT);
    if (kept === "1") return "still";
    return kept === "0" ? "moving" : null;
  } catch {
    return null; // A private window keeps nothing.
  }
}

function keep(): void {
  try {
    localStorage.setItem(KEPT, choice === "still" ? "1" : "0");
  } catch {
    // A private window keeps nothing.
  }
}

/** The button is always there: a desktop can ask for less motion without its user knowing it. */
export function startMotionButton(): void {
  const button = find("[data-motion]");
  const word = find("[data-motion-word]");
  if (!button || !word) return;
  const show = () => {
    // The styles read it here.
    if (choice === "moving") document.documentElement.dataset["moves"] = "";
    else delete document.documentElement.dataset["moves"];
    button.classList.toggle("stopped", isStill());
    word.textContent = isStill() ? "Start motion" : "Stop motion";
  };
  const tell = () => {
    show();
    listeners.forEach((listener) => {
      listener();
    });
  };
  choice = recall();
  show();
  button.addEventListener("click", () => {
    choice = isStill() ? "moving" : "still";
    keep();
    tell();
  });
  system.addEventListener("change", tell);
}
