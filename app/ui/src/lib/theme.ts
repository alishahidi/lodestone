import type { Theme } from "@/bindings";

function show(light: boolean): void {
  document.documentElement.classList.toggle("light", light);
  document.documentElement.classList.toggle("dark", !light);
}

/**
 * Applies a theme to <html>: dark by default, `.light` for light. "System" follows the computer, also when it changes
 * later, until the returned function is called.
 */
export function followTheme(theme: Theme): () => void {
  const system = theme === "system" ? window.matchMedia?.("(prefers-color-scheme: light)") : undefined;
  const apply = () => show(theme === "light" || Boolean(system?.matches));
  apply();
  system?.addEventListener("change", apply);
  return () => system?.removeEventListener("change", apply);
}
