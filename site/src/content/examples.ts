import type { AppWord } from "../components/app/words";

/** One line of what Lodestone says that it understood. */
export interface SaidLine {
  text: string;
  look?: "strong" | "quiet" | "asks";
}

/** What a visitor can write in the example, and what Lodestone answers. */
export interface RequestExample {
  id: "big" | "open" | "ask";
  /** The button that chooses it. */
  choice: string;
  request: string;
  understood: readonly SaidLine[];
  /** What the main button does. */
  note: string;
  button: AppWord;
  /** Whether there are other ways beside the main button. */
  hasWays: boolean;
  field: AppWord;
  send: AppWord;
}

const inOwnCurrency = "Add support for invoices in the customer's own currency";

export const requests: readonly [RequestExample, ...RequestExample[]] = [
  {
    id: "big",
    choice: "A big request",
    request: inOwnCurrency,
    understood: [
      { text: "Something new", look: "strong" },
      { text: inOwnCurrency },
      { text: "The change is in your folder.", look: "quiet" },
    ],
    note: "Fits by its size. Lodestone first says how big it is. You approve the tasks.",
    button: "Plan it",
    hasWays: true,
    field: "Is something different? Say it here.",
    send: "Correct it",
  },
  {
    id: "open",
    choice: "An unclear one",
    request: "make it better",
    understood: [
      { text: "One question first", look: "strong" },
      { text: "Something works better.", look: "quiet" },
      { text: "What should be different?", look: "asks" },
    ],
    note: "Fits by its size. One session at once. No plan and no review.",
    button: "Do it now",
    hasWays: true,
    field: "Your answer",
    send: "Answer",
  },
  {
    id: "ask",
    choice: "Only a question",
    request: "Why do two invoices show different totals?",
    understood: [{ text: "Only an answer", look: "strong" }, { text: "Why do two invoices show different totals?" }],
    note: "One session reads and answers. No file is changed.",
    button: "Get the answer",
    hasWays: false,
    field: "Is something different? Say it here.",
    send: "Correct it",
  },
];

/** The class of a line of what was understood. */
export const lineClass = ({ look }: SaidLine): string =>
  ({ strong: "b", quiet: "mut", asks: "hum", plain: "" })[look ?? "plain"];

/** The other ways to do a request. */
export const ways: readonly { word: AppWord; what: AppWord }[] = [
  { word: "As one task", what: "One task with your checks and a review." },
  { word: "Do it now", what: "One session at once. No plan and no review." },
  { word: "Do it now, with checks", what: "The same, and your checks run after it." },
];

/** The questions before planning. Each answer names the part of the plan that it changes. */
export const questions = [
  {
    id: "currencies",
    text: "Which currencies should the first version support?",
    answers: [
      { text: "EUR, USD and GBP", plan: "Euro, dollar and pound at first" },
      { text: "Any ISO 4217 code", plan: "Any ISO 4217 code" },
    ],
  },
  {
    id: "rates",
    text: "Where do exchange rates come from?",
    answers: [
      { text: "A daily rate file", plan: "Read the daily rate file" },
      { text: "A rates provider API", plan: "Get the rates from the provider's API" },
    ],
  },
  {
    id: "moment",
    text: "When is the rate fixed?",
    answers: [
      { text: "When the invoice is issued", plan: "Fix the rate when an invoice is issued" },
      { text: "When it is paid", plan: "Fix the rate when an invoice is paid" },
    ],
  },
] as const;

/** The links of billing-api: what both projects agreed on for each, and one use that stands behind it. */
export const projectLinks = [
  {
    id: "api",
    project: "web-app",
    what: "calls its API",
    note: "InvoiceLine.amountMinor is a whole number of minor units. GET /invoices is paged, 50 per page.",
    use: { name: "GET /invoices", at: "src/api/invoices.ts:27", fits: true },
  },
  {
    id: "library",
    project: "shared-lib",
    what: "is a library it uses",
    note: "@acme/money counts in minor units. Money.fromMajor() still takes the old numbers.",
    use: { name: "@acme/money", at: "package.json:14", fits: true },
  },
  {
    id: "events",
    project: "mobile",
    what: "gets events from it",
    note: "invoice.paid is sent once for each invoice, with its id and its currency.",
    use: { name: "invoice.voided", at: "app/src/main/kotlin/Events.kt:22", fits: false },
  },
  {
    id: "config",
    project: "infra",
    what: "shares config with it",
    note: "The names of the database and of the queues come from infra.",
    use: { name: "DATABASE_URL", at: "src/main/resources/application.yml:6", fits: true },
  },
] as const;

/** The task that the window shows in both directions of writing. */
export const windowTask = {
  ltr: "Add idempotency keys to POST /invoices",
  rtl: "جلوی ثبت دوباره‌ی یک فاکتور را بگیر",
} as const;
