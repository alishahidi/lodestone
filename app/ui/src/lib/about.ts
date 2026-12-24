import type { About } from "@/bindings";

const FORM = "https://github.com/alishahidi/lodestone/issues/new";

/** What a report says about this Lodestone. The user reads it here first, and can change it in the form. */
export function reportFacts(about: About, claude: string | null | undefined) {
  return [
    { id: "version", name: "Version of Lodestone", value: about.version },
    { id: "system", name: "Your system", value: about.system },
    ...(claude ? [{ id: "claude", name: "Version of Claude Code", value: claude }] : []),
  ];
}

/** The address of the form for problems on GitHub, with the facts filled in. The names are those of `problem.yml`. */
export function reportAddress(facts: { id: string; value: string }[]): string {
  const query = new URLSearchParams({ template: "problem.yml" });
  for (const { id, value } of facts) query.set(id, value);
  return `${FORM}?${query}`;
}

/** "an alpha", "a beta". */
export const withArticle = (stage: string): string => `${/^[aeiou]/.test(stage) ? "an" : "a"} ${stage}`;
/** "Alpha" */
export const asName = (stage: string): string => stage.charAt(0).toUpperCase() + stage.slice(1);
