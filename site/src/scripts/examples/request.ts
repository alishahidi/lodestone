import { lineClass, requests } from "../../content/examples";
import { find, findAll, findParts, press, setWord, textElement } from "../dom";

/** A request, and what Lodestone understood. */
export function startRequest(): void {
  const example = find("[data-request]");
  const choices = findAll("[data-request-choice]");
  const parts =
    example &&
    findParts(example, {
      text: "[data-request-text]",
      understood: "[data-understood]",
      field: "[data-correct-field]",
      send: "[data-correct]",
      note: "[data-request-note]",
      main: "[data-request-main]",
      more: "[data-ways-button]",
      ways: "[data-ways]",
    });
  if (!parts) return;
  const { text, understood, field, send, note, main, more, ways } = parts;

  const showWays = (isOpen: boolean) => {
    ways.hidden = !isOpen;
    more.setAttribute("aria-expanded", String(isOpen));
  };
  for (const choice of choices) {
    choice.addEventListener("click", () => {
      const chosen = requests.find(({ id }) => id === choice.dataset["requestChoice"]);
      if (!chosen) return;
      press(choices, choice);
      text.textContent = chosen.request;
      understood.replaceChildren(...chosen.understood.map((line) => textElement("p", lineClass(line), line.text)));
      note.textContent = chosen.note;
      field.textContent = chosen.field;
      setWord(send, chosen.send);
      setWord(main, chosen.button);
      more.hidden = !chosen.hasWays;
      for (const way of findAll("li", ways)) way.hidden = way.dataset["way"] === chosen.button;
      showWays(false);
    });
  }
  more.addEventListener("click", () => {
    showWays(ways.hidden === true);
  });
  more.closest("[data-request]")?.addEventListener("keydown", (event) => {
    if (!(event instanceof KeyboardEvent) || event.key !== "Escape" || ways.hidden) return;
    showWays(false);
    more.focus();
  });
}
