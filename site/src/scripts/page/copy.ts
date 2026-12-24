import { find, findAll } from "../dom";

const SHOWN_MS = 1800;

async function copy(code: HTMLElement): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(code.textContent.trim());
    return true;
  } catch {
    // Not every browser allows it. The command is marked, so that the visitor can copy it by hand.
    getSelection()?.selectAllChildren(code);
    return false;
  }
}

/** The buttons that copy a command. */
export function startCopy(): void {
  for (const command of findAll("[data-command]")) {
    const button = find("[data-copy]", command);
    const code = find("code", command);
    if (!button || !code) continue;
    button.addEventListener("click", () => {
      void copy(code).then((isCopied) => {
        button.textContent = isCopied ? "Copied" : "Ctrl C";
        setTimeout(() => {
          button.textContent = "Copy";
        }, SHOWN_MS);
      });
    });
  }
}
