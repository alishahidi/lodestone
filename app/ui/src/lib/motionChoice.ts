import { readStored, writeStored } from "./storage";

/** How much may move: what the computer asks for, everything, or little. */
export type MotionChoice = "system" | "full" | "less";

const KEY = "lodestone.motion";
const wantsLess = () => window.matchMedia?.("(prefers-reduced-motion: reduce)");

/** What the user chose on this computer. */
export function readMotion(): MotionChoice {
  const kept = readStored(KEY);
  return kept === "full" || kept === "less" ? kept : "system";
}

/** The one place that says whether little may move. The styles read the same from `<html data-motion>`. */
export const isLessMotion = (): boolean => document.documentElement.dataset.motion === "less";

function apply(): void {
  const choice = readMotion();
  const isLess = choice === "less" || (choice === "system" && Boolean(wantsLess()?.matches));
  document.documentElement.dataset.motion = isLess ? "less" : "full";
}

/** Remembers the choice, and shows it at once. */
export function setMotion(choice: MotionChoice): void {
  writeStored(KEY, choice);
  apply();
}

/** Applies the choice before anything is drawn, and follows the computer when it changes its mind. */
export function followMotion(): () => void {
  const system = wantsLess();
  apply();
  system?.addEventListener("change", apply);
  return () => system?.removeEventListener("change", apply);
}
