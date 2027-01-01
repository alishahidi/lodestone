import { projectLinks } from "../../content/examples";
import { find, findAll, findParts, press, setStatus } from "../dom";

/** The links between projects: each one shows what both agreed on, and a use behind it. */
export function startLinks(): void {
  const example = find("[data-map]");
  const parts =
    example &&
    findParts(example, {
      note: "[data-link-note]",
      state: "[data-link-state]",
      use: "[data-link-use]",
      at: "[data-link-at]",
    });
  if (!parts) return;
  const { note, state, use, at } = parts;
  const buttons = findAll("[data-link]", example);
  const lines = findAll<SVGPathElement>("[data-line]", example);
  for (const button of buttons) {
    button.addEventListener("click", () => {
      const link = projectLinks.find(({ id }) => id === button.dataset["link"]);
      if (!link) return;
      press(buttons, button);
      note.textContent = link.note;
      setStatus(state, link.use.fits ? "done" : "failed", link.use.fits ? "fits" : "does not fit");
      use.textContent = link.use.name;
      at.textContent = link.use.at;
      for (const line of lines) line.classList.toggle("on", line.dataset["line"] === link.id);
    });
  }
}

/** A proposal in the Inbox. */
export function startProposal(): void {
  const example = find("[data-proposal]");
  const parts =
    example &&
    findParts(example, { accept: "[data-accept]", reject: "[data-reject]", outcome: "[data-proposal-outcome]" });
  if (!parts) return;
  const { accept, reject, outcome } = parts;
  accept.addEventListener("click", () => {
    outcome.hidden = false;
    setStatus(outcome, "done", "accepted");
  });
  reject.addEventListener("click", () => {
    outcome.hidden = false;
    setStatus(outcome, "todo", "rejected");
  });
}
