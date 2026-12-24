import { find, findAll, findParts, setStatus, setWord } from "../dom";

/** A command that waits for an answer. */
export function startPermission(): void {
  const example = find("[data-permission]");
  const parts =
    example && findParts(example, { question: "[data-permission-question]", result: "[data-permission-result]" });
  if (!parts) return;
  const { question, result } = parts;
  for (const button of findAll("[data-permission-answer]", question)) {
    button.addEventListener("click", () => {
      question.hidden = true;
      result.hidden = false;
      result.textContent = button.dataset["permissionAnswer"] ?? "";
      result.focus({ preventScroll: true });
    });
  }
}

/** One change in several projects, which waits for its approval. */
export function startApproval(): void {
  const example = find("[data-approval]");
  const all = example && find("[data-approve-all]", example);
  if (!all) return;
  const projects = findAll("[data-approval-project]", example).flatMap((project) => {
    const parts = findParts(project, { button: "[data-approve-one]", state: "[data-approval-state]" });
    return parts ? [parts] : [];
  });
  const isApproved = ({ button }: { button: HTMLElement }) => button.hasAttribute("disabled");
  const approve = (project: (typeof projects)[number]) => {
    project.button.setAttribute("disabled", "");
    setWord(project.button, "Approved");
    setStatus(project.state, "done", "approved");
    // As in the app: with nothing left to approve, the button for all of them goes.
    if (projects.every(isApproved)) all.hidden = true;
  };
  for (const project of projects) {
    project.button.addEventListener("click", () => {
      approve(project);
      example.focus({ preventScroll: true });
    });
  }
  all.addEventListener("click", () => {
    projects.forEach(approve);
    example.focus({ preventScroll: true });
  });
}
