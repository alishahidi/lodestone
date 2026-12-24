/**
 * Facts that the page tells and the app decides. A test compares each one with its source, so a change there fails until
 * the page follows. `finds` has one group: the value.
 */
interface Fact {
  value: string;
  file: string;
  finds: RegExp;
}

export const facts = {
  warnPercent: { value: "70", file: "crates/lodestone-domain/src/settings.rs", finds: /warn_pct: (\d+),/ },
  pausePercent: { value: "90", file: "crates/lodestone-domain/src/settings.rs", finds: /pause_pct: (\d+),/ },
  stopPercent: { value: "100", file: "crates/lodestone-domain/src/settings.rs", finds: /stop_pct: (\d+),/ },
  tasksAtOnce: {
    value: "3",
    file: "crates/lodestone-domain/src/settings.rs",
    finds: /\(1\.\.=(\d+)\)\.contains\(&self\.concurrency\)/,
  },
  sameErrors: {
    value: "3",
    file: "crates/lodestone-runner/src/spec.rs",
    finds: /DEFAULT_LOOP_THRESHOLD: u32 = (\d+);/,
  },
  rust: { value: "1.95", file: "Cargo.toml", finds: /rust-version = "([\d.]+)"/ },
  node: { value: "22", file: "docs/development/getting-started.md", finds: /Node\.js (\d+) or newer/ },
  pnpm: { value: "12", file: "package.json", finds: /"packageManager": "pnpm@(\d+)\./ },
} as const satisfies Record<string, Fact>;

/** The languages whose commands Lodestone finds by itself, by the functions of `detect.rs` that find them. */
export const languages: readonly { name: string; finders: readonly string[] }[] = [
  { name: "Rust", finders: ["cargo"] },
  { name: "JavaScript", finders: ["node"] },
  { name: "TypeScript", finders: ["node"] },
  { name: "Python", finders: ["python"] },
  { name: "Go", finders: ["go"] },
  { name: "Java", finders: ["maven", "gradle"] },
  { name: ".NET", finders: ["dotnet"] },
  { name: "PHP", finders: ["php"] },
  { name: "Ruby", finders: ["ruby"] },
];

const names = languages.map(({ name }) => name);

/** "Rust, Go and Ruby" */
export const languageList = `${names.slice(0, -1).join(", ")} and ${names.at(-1) ?? ""}`;

const numbers: Record<string, string> = { "1": "one", "2": "two", "3": "three", "4": "four", "5": "five" };

/** "three" for "3". */
export const inWords = (value: string): string => numbers[value] ?? value;
