/**
 * The AI tools and the systems that Lodestone works with. When one more works, set `works` to true and put it after the
 * others that do. Claude Code and Linux are also named in the first view, in "what you need", in the questions and at
 * the end.
 */
export const supported: readonly { name: string; works: boolean }[] = [
  { name: "Claude Code", works: true },
  { name: "Linux", works: true },
  { name: "Anthropic API", works: false },
  { name: "OpenAI Codex", works: false },
  { name: "OpenAI API", works: false },
  { name: "Other AI APIs", works: false },
  { name: "Windows", works: false },
  { name: "macOS", works: false },
];
