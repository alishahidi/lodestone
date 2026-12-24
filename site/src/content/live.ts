import type { LogLine } from "../components/app/log";
import type { Mark } from "../components/app/Tape.astro";

interface LiveTask {
  task: string;
  project: string;
  title: string;
  model: string;
  attempt: number;
  kind: "run" | "verify";
  tape: readonly Mark[];
  lines: readonly LogLine[];
  begins: number;
}

const line = (time: string, what: string, text: string): LogLine => ({ time, what, text });
const reviewed = (time: string) => line(time, "review", "The work is reviewed now.");

/** Three tasks at work in three projects. The first one asks after its seventh line. */
export const asking: LiveTask = {
  task: "BIL-32",
  project: "billing-api",
  title: "Add idempotency keys to POST /invoices",
  model: "sonnet",
  attempt: 1,
  kind: "run",
  tape: ["read", "edit", "read", "edit", "checkpoint", "ran", "read", "edit", "ran", "failed", "now"],
  begins: 5,
  lines: [
    line("22:20", "Read", "IdempotencyFilter.java"),
    line("22:21", "Edit", "IdempotencyFilter.java"),
    line("22:21", "Write", "IdempotencyStore.java"),
    line("22:22", "Bash", "./gradlew compileJava"),
    line("22:22", "out", "BUILD SUCCESSFUL in 6s"),
    line("22:23", "Bash", "./gradlew test"),
    line("22:23", "failed", "IdempotencyTest > needs a database FAILED"),
    { ...line("22:24", "Bash", "docker compose up -d"), after: "yes" },
    { ...line("22:24", "out", "Container billing-db Started"), after: "yes" },
    { ...line("22:25", "Bash", "./gradlew test"), after: "yes" },
    { ...line("22:25", "out", "BUILD SUCCESSFUL in 14s"), after: "yes" },
    { ...reviewed("22:26"), after: "yes" },
    { ...line("22:24", "denied", "docker compose up -d"), after: "no" },
    { ...line("22:24", "Claude", "The tests need a database. I stop here."), after: "no", by: "agent" },
  ],
};

export const others: readonly LiveTask[] = [
  {
    task: "SHA-10",
    project: "shared-lib",
    title: "Publish money helpers as an ES module",
    model: "sonnet",
    attempt: 1,
    kind: "run",
    tape: ["read", "read", "edit", "checkpoint", "ran", "edit", "read", "edit", "checkpoint", "now"],
    begins: 4,
    lines: [
      line("22:21", "Read", "package.json"),
      line("22:21", "Read", "tsconfig.build.json"),
      line("22:22", "Edit", "package.json"),
      line("22:22", "Write", "src/index.mjs"),
      line("22:23", "Bash", "npm run build"),
      line("22:23", "out", "Build finished in 4s"),
      line("22:24", "Edit", "src/money.ts"),
      line("22:24", "Bash", "npm test"),
      line("22:25", "out", "37 passed"),
      reviewed("22:26"),
    ],
  },
  {
    task: "WEB-23",
    project: "web-app",
    title: "Virtualise the invoice table",
    model: "haiku",
    attempt: 2,
    kind: "verify",
    tape: ["read", "edit", "edit", "checkpoint", "ran", "failed", "read", "edit", "ran", "ran", "now"],
    begins: 6,
    lines: [
      line("22:20", "Edit", "InvoiceTable.tsx"),
      line("22:21", "Bash", "npm test"),
      line("22:21", "failed", "InvoiceTable > keeps the scroll position"),
      line("22:22", "Grep", "scrollTop"),
      line("22:22", "Edit", "useVirtualRows.ts"),
      line("22:23", "Bash", "npm test"),
      line("22:23", "out", "214 passed"),
      reviewed("22:24"),
    ],
  },
];
