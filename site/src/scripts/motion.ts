import { find } from "./dom";

const KEPT = "lodestone-still";
const calm = matchMedia("(prefers-reduced-motion: reduce)");
const listeners = new Set<() => void>();
let isStopped = false;

/** The visitor's system asks for less motion: everything is shown at its end. */
export const isCalm = (): boolean => calm.matches;

/** Nothing moves by itself: the system asks for it, or the visitor pressed "Stop motion". */
export const isStill = (): boolean => calm.matches || isStopped;

/** Calls back when motion is stopped, started, or no longer wanted by the system. */
export function onMotionChange(listener: () => void): void {
  listeners.add(listener);
}

function recall(): boolean {
  try {
    return localStorage.getItem(KEPT) === "1";
  } catch {
    return false; // A private window keeps nothing.
  }
}

function keep(): void {
  try {
    localStorage.setItem(KEPT, isStopped ? "1" : "");
  } catch {
    // A private window keeps nothing.
  }
}

export function startMotionButton(): void {
  const button = find("[data-motion]");
  const word = find("[data-motion-word]");
  if (!button || !word) return;
  const show = () => {
    button.hidden = calm.matches;
    button.classList.toggle("stopped", isStopped);
    word.textContent = isStopped ? "Start motion" : "Stop motion";
  };
  isStopped = recall();
  show();
  button.addEventListener("click", () => {
    isStopped = !isStopped;
    keep();
    show();
    listeners.forEach((listener) => {
      listener();
    });
  });
  calm.addEventListener("change", () => {
    show();
    listeners.forEach((listener) => {
      listener();
    });
  });
}
