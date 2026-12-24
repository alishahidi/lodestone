import { find, findAll, findParts, setStatus, setWord } from "../dom";
import { isStill } from "../motion";

const CHECKS_MS = 900;

/** A place where two changes do not fit: the visitor decides it, tries it and finishes the merge. */
export function startMerge(): void {
  const example = find("[data-merge]");
  const parts =
    example &&
    findParts(example, {
      state: "[data-merge-state]",
      code: "[data-merge-code]",
      finish: "[data-merge-finish]",
      attempt: "[data-merge-try]",
      outcome: "[data-merge-outcome]",
    });
  if (!parts) return;
  const { state, code, finish, attempt, outcome } = parts;
  const sides = findAll<HTMLInputElement>("input", example);
  let step: "undecided" | "decided" | "sure" | "merged" = "undecided";
  let timer = 0;

  const decided = () => {
    step = "decided";
    clearTimeout(timer);
    setWord(finish, "Finish the merge");
    finish.classList.add("pri");
    attempt.hidden = false;
    attempt.removeAttribute("aria-busy");
    outcome.hidden = true;
    for (const button of [attempt, finish]) button.setAttribute("aria-disabled", "false");
    for (const side of sides) side.disabled = false;
  };
  const merged = () => {
    step = "merged";
    clearTimeout(timer);
    setWord(finish, "Undo the merge");
    finish.classList.remove("pri");
    attempt.hidden = true;
    setStatus(outcome, "done", "Merged");
    outcome.hidden = false;
    for (const side of sides) side.disabled = true;
  };
  for (const side of sides) {
    side.addEventListener("change", () => {
      code.textContent = side.value;
      setStatus(state, "done", "Decided");
      decided();
    });
  }
  finish.addEventListener("click", () => {
    if (step === "decided") {
      step = "sure";
      setWord(finish, "Merge it now");
    } else if (step === "sure") merged();
    else if (step === "merged") decided();
  });
  attempt.addEventListener("click", () => {
    if (step === "undecided" || attempt.hasAttribute("aria-busy")) return;
    outcome.hidden = true;
    attempt.setAttribute("aria-busy", "true");
    timer = window.setTimeout(
      () => {
        attempt.removeAttribute("aria-busy");
        setStatus(outcome, "done", "Tests");
        outcome.hidden = false;
      },
      isStill() ? 0 : CHECKS_MS,
    );
  });
}
