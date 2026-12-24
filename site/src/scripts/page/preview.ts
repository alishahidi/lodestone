import { find } from "../dom";

/** A preview shows invented files. Wherever it is opened from but this computer, it shows nothing. */
export function guardPreview(): void {
  if (!find("[data-preview]")) return;
  if (["localhost", "127.0.0.1", "[::1]"].includes(location.hostname)) return;
  document.body.textContent = "This preview works only on the computer that built it.";
}
