import type { StatusKind } from "../components/app/status";
import type { SignWord } from "../components/app/words";

/* The caller names the kind of element that the page has there, as with querySelector. */
/* eslint-disable @typescript-eslint/no-unnecessary-type-parameters */

/** The first element that fits, or null when its section is not on the page. */
export const find = <T extends Element = HTMLElement>(selector: string, inside: ParentNode = document): T | null =>
  inside.querySelector<T>(selector);

export const findAll = <T extends Element = HTMLElement>(selector: string, inside: ParentNode = document): T[] => [
  ...inside.querySelectorAll<T>(selector),
];

/* eslint-enable @typescript-eslint/no-unnecessary-type-parameters */

/** Elements by name, or null when one of them is missing: then the example stays as it is in the HTML. */
export function findParts<K extends string>(
  inside: ParentNode,
  selectors: Record<K, string>,
): Record<K, HTMLElement> | null {
  const parts: Partial<Record<K, HTMLElement>> = {};
  for (const key of Object.keys(selectors) as K[]) {
    const element = find(selectors[key], inside);
    if (!element) return null;
    parts[key] = element;
  }
  return parts as Record<K, HTMLElement>;
}

/** Marks the one of several buttons that is chosen. */
export function press(buttons: readonly HTMLElement[], chosen: HTMLElement | undefined): void {
  for (const button of buttons) button.setAttribute("aria-pressed", String(button === chosen));
}

/** Changes the word of a button. One with an icon keeps it. */
export function setWord(button: HTMLElement, word: SignWord): void {
  (find("span", button) ?? button).textContent = word;
}

/** Changes the sign of a status, and its word when it shows one. */
export function setStatus(element: HTMLElement, kind: StatusKind, word?: SignWord): void {
  element.classList.remove(...[...element.classList].filter((name) => name.startsWith("st-")));
  element.classList.add(`st-${kind}`);
  if (word !== undefined) element.textContent = word;
}

/** An element with a class and a text. */
export function textElement(tag: "p" | "span", className: string, text: string): HTMLElement {
  const element = document.createElement(tag);
  if (className) element.className = className;
  element.textContent = text;
  return element;
}
