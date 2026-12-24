import { find, findAll, findParts, setStatus, setWord } from "../dom";

/** The questions before planning, and the plan that their answers change. */
export function startPlan(): void {
  const questions = find("[data-questions]");
  const plan = find("[data-plan]");
  const parts = plan && findParts(plan, { state: "[data-plan-state]", approve: "[data-approve]" });
  if (!questions || !parts) return;
  const { state, approve } = parts;
  const answers = findAll<HTMLInputElement>("input", questions);

  for (const answer of answers) {
    answer.addEventListener("change", () => {
      const text = find(`[data-answer="${answer.name}"]`, plan);
      const task = text?.closest("li");
      if (!text || !task) return;
      text.textContent = answer.value;
      task.classList.remove("changed");
      task.getBoundingClientRect(); // Starts the animation again.
      task.classList.add("changed");
    });
  }

  let isApproved = false;
  approve.addEventListener("click", () => {
    isApproved = !isApproved;
    findAll(".st", find("[data-tasks]", plan) ?? plan).forEach((sign, i) => {
      setStatus(sign, isApproved && i === 0 ? "run" : "todo");
    });
    state.textContent = isApproved ? "work has started" : "wait for your approval";
    setWord(approve, isApproved ? "Start the example again" : "Approve and start");
    approve.classList.toggle("pri", !isApproved);
    for (const answer of answers) answer.disabled = isApproved;
  });
}
