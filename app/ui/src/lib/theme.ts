import type { Theme } from "@/bindings";

/** Applies a theme to <html>: dark by default, `.light` for light. */
export function applyTheme(theme: Theme): void {
  const light =
    theme === "light" ||
    (theme === "system" && window.matchMedia?.("(prefers-color-scheme: light)").matches);
  document.documentElement.classList.toggle("light", Boolean(light));
  document.documentElement.classList.toggle("dark", !light);
}
