/**
 * What sort of message somebody wrote, found by its words and without Claude Code. Only what is clear counts: everything else is
 * "work", and Claude Code reads it. The user sees what was found, and can always give the words to Claude Code instead.
 */
export type Intent =
  /** Something to make, change, find out or merge. */
  | "work"
  /** A plan is asked for by name. */
  | "plan"
  /** What runs, waits or is done. The database knows it. */
  | "status"
  /** What was used. The database knows it. */
  | "cost"
  /** Which rules count. The library knows it. */
  | "rules"
  /** A rule should be made or changed. */
  | "rule"
  /** A task should stop. */
  | "stop"
  /** A task should go on. */
  | "go_on"
  /** A greeting, or a question about nothing in the project. */
  | "talk";

export interface Meant {
  intent: Intent;
  /** The task that is named, such as BIL-12. */
  task: string | null;
  /** The words without a command such as "/plan". */
  words: string;
  /** The user said it with a command, or wrote nothing else. Without that it is a guess, and only offered. */
  isSure: boolean;
}

/** The commands after a slash, for those who like to choose. */
export const slashes: { word: string; intent: Intent; what: string }[] = [
  { word: "plan", intent: "plan", what: "Write a plan first" },
  { word: "rule", intent: "rule", what: "Add or change a rule" },
  { word: "status", intent: "status", what: "What runs and what waits" },
  { word: "cost", intent: "cost", what: "What was used" },
  { word: "rules", intent: "rules", what: "Which rules count here" },
  { word: "talk", intent: "talk", what: "Just talk, nothing changes" },
];

const KEY = /\b([A-Z][A-Z0-9]{1,9}-\d{1,6})\b/i;

/** Persian is written with two sorts of ی and ک, and with or without the half space. */
export const plain = (text: string) => text.toLowerCase().replaceAll("’", "'").replaceAll("ي", "ی").replaceAll("ك", "ک").replaceAll("\u200c", " ").replace(/\s+/g, " ").trim();

/** Words that ask for more than an answer. With one of them a short question is no longer only a question. */
const WORK = /\b(fix|make|build|add|write|create|change|merge|commit|push|remove|refactor|rename|update|implement|deploy|document)\b|بساز|درست کن|عوض کن|اضافه کن|بنویس|مرج|پاک کن/;

const signs: [Exclude<Intent, "work">, RegExp][] = [
  ["talk", /^(hi|hello|hey|good (morning|evening|afternoon)|thanks|thank you|thx|سلام|درود|ممنون|مرسی|خسته نباشی)( (there|claude|lodestone|all|again|چطوری|خوبی|دوست من))*[\s!.,،؟?]*$/],
  ["rule", /^(please )?(add|make|write|create|change|shorten|edit|update) (a |an |the |this |my |our |new )*(new )?rules?\b|^(make|keep) (this|the|that) rule\b|^(new rule|rule)\s*:|^from now on\b|^(یه|یک)? ?(قانون|رول)( جدید)? ?(اضافه کن|بساز|بنویس|بذار|:)|^از این به بعد/],
  ["rules", /\b(which|what|show( me)?( all)?|list( all)?|see)\b.{0,16}\brules?\b(?!.*\b(say|says|mean|means)\b)|(کدوم|کدام|چه) (قانون|رول)/],
  ["cost", /\b(how much|what)\b.{0,30}\b(cost|costs|spent|spend|used|budget|tokens?)\b|\b(tokens?|budget) (left|used|today)\b|چقدر (خرج|هزینه|توکن)|(هزینه|خرج|توکن) (امروز|این ماه)/],
  ["status", /^(what|whats|what's|which|is|are|show( me)?)\b.{0,24}\b(running|going on|in progress|waiting for me|waiting|needs me|open tasks?|happening)\b( \w+){0,2}[\s?.!]*$|^(status|any news|where are we)\b|^(چی|چه چیزی|چه کاری) (در حال|داره)|^(وضعیت|چه خبر)|(چی|کدوم) .{0,12}(در حال اجرا|منتظر منه)|^(الان |الآن )?(چی|چه چیزی) (داره |دارد )?(اجرا|انجام) (میشه|می شه|می شود|میشود)[\s؟?!.]*$/],
  ["plan", /^(please |can you |could you |lets |let's )*(plan|make (me )?a plan|write (me )?a plan|draw up a plan|create a plan|roadmap)\b|^(یه|یک) (پلن|برنامه|نقشه راه)|^(برنامه ریزی|پلن) |(پلن|برنامه) (بنویس|بریز|بچین)/],
];

/** Stopping and going on count only for a task that is named: "stop the timer" is work. */
const STOP = /^(please )?(stop|pause|hold|halt|cancel)\b|(رو|را) (متوقف|نگه|استاپ)|وایسا|متوقف کن/;
const GO_ON = /^(please )?(go on|continue|resume|unpause|carry on)\b|ادامه بده|از سر بگیر/;

export function intentOf(text: string): Meant {
  const words = text.trim();
  const slash = /^\/(\w+)(?:\s+|$)/.exec(words);
  const command = slashes.find((s) => s.word === slash?.[1]?.toLowerCase());
  const task = KEY.exec(words)?.[1]?.toUpperCase() ?? null;
  const rest = words.slice(slash?.[0].length ?? 0).trim();
  // "/status returns 500, fix it" speaks of a route, and not to Lodestone.
  const needsNoWords = command && ["status", "cost", "rules"].includes(command.intent);
  if (command && !(needsNoWords && rest)) return { intent: command.intent, task, words: rest, isSure: true };
  const meant = (intent: Intent): Meant => ({ intent, task, words, isSure: intent === "talk" });
  const said = plain(words);
  // A long message says more than one thing.
  if (!said || said.length > 400) return meant("work");
  if (task && said.length < 80) {
    if (STOP.test(said)) return meant("stop");
    if (GO_ON.test(said)) return meant("go_on");
  }
  const found = signs.find(([, sign]) => sign.test(said))?.[0];
  if (!found) return meant("work");
  // "What is running, and fix it" is work. A plan and a rule are made with the same words as work.
  const asksOnly = found === "status" || found === "cost" || found === "rules";
  if (asksOnly && (WORK.test(said) || said.length > 120)) return meant("work");
  return meant(found);
}

/** The word after a `/` in which the user writes now, or null. A path such as `src/api` is none. */
export function wordAfterSlash(text: string, caret: number): string | null {
  return /(?:^|\s)\/([^\s/]*)$/.exec(text.slice(0, caret))?.[1] ?? null;
}

/** Whether the words ask for a merge. It is a guess for what the box says before Claude Code reads them. */
export const asksForMerge = (text: string) => /\bmerg(e|ing)\b|\b(bring|pull)\s+\S+\s+in(to)?\b|(^|\s)(مرج|ادغام)(\s|$)/i.test(text);

/** Words before a colon that say what sort of commit it is. A project with such a name needs an "in" before it. */
const commitKinds = ["fix", "feat", "test", "docs", "chore", "refactor", "build", "ci", "perf", "style", "revert"];

/**
 * The project that the words begin with: "in web-app, fix it", "web-app: fix it" or "در web-app". One that only stands in them is not
 * meant, and neither is the first one of a list. An address such as "web-app:8080" is no project.
 */
export function projectAtStart<P extends { name: string }>(text: string, projects: P[]): P | null {
  const said = text.trimStart().toLowerCase();
  /** What stands after the name, when the words begin with `lead` and the name. */
  const after = (lead: RegExp, name: string) => {
    const from = lead.exec(said)?.[0].length;
    return from !== undefined && said.startsWith(name, from) ? said.slice(from + name.length) : null;
  };
  /** Whether another project comes next, as in a list. In "web-app, mobile users" the name is only a word. */
  const goesOn = (rest: string, own: string) => {
    const [, link = "", next = ""] = /^\s*([,،]\s*(?:(?:and|و)\s+)?|(?:and|و)\s+)(?:(?:in|در|توی|تو)\s+)?([^]*)$/.exec(rest) ?? [];
    return projects.some(({ name }) => {
      const other = name.trim().toLowerCase();
      if (!link || !other || other === own || !next.startsWith(other)) return false;
      const end = next.slice(other.length);
      return /and|و/.test(link) ? /^(\s|[,،:]|$)/.test(end) : /^\s*([,،:]|$|(and|و)\s)/.test(end);
    });
  };
  const begins = ({ name }: P) => {
    const own = name.trim().toLowerCase();
    if (!own) return false;
    const byIn = after(/^in\s+(the\s+)?(project\s+)?/, own);
    const byFa = after(/^(در|توی|تو)\s+(پروژه\s+)?/, own);
    const bare = commitKinds.includes(own) ? null : after(/^/, own);
    const isIt = /^\s*([,،]|:(\s|$))/.test(byIn ?? "") || /^\s*:(\s|$)/.test(bare ?? "") || /^(\s|[,،]|:\s)/.test(byFa ?? "");
    return isIt && !goesOn(byIn ?? byFa ?? "", own);
  };
  // "billing" is no "billing-api": the longest name that fits is meant.
  return projects.filter(begins).toSorted((a, b) => b.name.length - a.name.length)[0] ?? null;
}
