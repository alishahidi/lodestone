import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

/** What an entry of our own select says, without the word at its end. */
export const wordOf = (option: HTMLElement) => option.querySelector("[dir=auto]")?.textContent;

/** Opens a select and takes an entry, as the user does. */
export async function choose(control: HTMLElement, label: string | RegExp) {
  await userEvent.click(control);
  const option = (await screen.findAllByRole("option")).find((o) => (typeof label === "string" ? wordOf(o) === label : label.test(wordOf(o) ?? "")));
  if (!option) throw new Error(`There is no entry "${String(label)}".`);
  await userEvent.click(option);
}

/** Opens a menu by the name of its button, and gives one of its entries. */
export async function entry(menu: string | RegExp, name: RegExp, box: Pick<ReturnType<typeof within>, "findByRole"> = screen) {
  await userEvent.click(await box.findByRole("button", { name: menu }, { timeout: 2000 }));
  return screen.findByRole("menuitem", { name });
}

/** Opens a menu and takes an entry. */
export async function take(menu: string | RegExp, name: RegExp, box?: Parameters<typeof entry>[2]) {
  await userEvent.click(await entry(menu, name, box));
}
