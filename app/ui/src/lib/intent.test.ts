import { expect, it } from "vitest";
import { asksForMerge, intentOf, wordAfterSlash, type Intent, projectAtStart } from "./intent";

/** Real-looking messages, also misspelled and mixed. A question must never become work that changes something by itself. */
const messages: Record<Intent, string[]> = {
  work: [
    "merge staging into this, tell me what changed and if it is safe, test it, and create a document",
    "make a login page", "fix the wrong total", "fix teh rounding pls", "add a plan field to the invoice",
    "why does the invoice show 0.99?", "how does login work?", "review my change", "find out why the totals are wrong and fix it",
    "write a document about the payment flow", "commit", "commit and push", "open a pull request", "pull the newest from main",
    "stop the timer when the user logs out", "continue the pagination on the second page", "BIL-12 needs a test too",
    "try BIL-12 again with Redis", "read the rules and tell me what they say", "what do our rules say about tests?",
    "make the cost column wider", "show the running total on the invoice", "rename the status field to state",
    "add the budget page to the menu", "remove the last one", "split task 3", "make it shorter", "make it better",
    "hello world page in the web app", "the pause button does nothing", "what is running on port 8080 and fix it",
    "لاگین رو درست کن", "استیجینگ رو توی این برنچ مرج کن، بگو چی عوض شد و تستش کن", "چرا مبلغ فاکتور اشتباهه؟",
    "یه مستند برای پرداخت بنویس", "این تابع رو توضیح بده", "تست‌ها رو اجرا کن", "یه صفحه لاگین بساز", "bug login ro fix kon",
    "دکمه status رو عوض کن",
  ],
  plan: [
    "plan the payment module", "please plan a customer portal", "make a plan for the new reports", "write me a plan for refunds",
    "let's plan the migration to PostgreSQL", "/plan the payment module", "create a plan: invoices in many currencies",
    "یه پلن برای ماژول پرداخت بنویس", "یک برنامه برای گزارش‌ها بریز", "roadmap for the next release",
  ],
  status: [
    "what is running?", "what's running now", "whats running", "what is waiting for me?", "which tasks are in progress?",
    "show me the open tasks", "status", "any news?", "is anything running?", "چه خبر؟", "وضعیت پروژه", "الان چی داره اجرا میشه؟", "چی اجرا می‌شه؟", "/status",
  ],
  cost: [
    "what did it cost today?", "how much did we spend this month?", "how many tokens left? how much budget", "what is the budget",
    "how much was used today", "tokens used today", "امروز چقدر خرج شد؟", "هزینه امروز", "چقدر توکن مصرف شد", "/cost",
  ],
  rules: [
    "which rules does this project get?", "what rules count here?", "show me the rules", "list all rules", "show all rules",
    "see the rules", "کدوم قانون‌ها اینجا هست؟", "چه رول‌هایی داریم", "/rules",
  ],
  rule: [
    "add a rule: always write tests", "make this rule shorter", "new rule: no console.log", "from now on write commits in English",
    "change the rule about tests", "please add a new rule about names", "rule: short sentences", "یه قانون اضافه کن: همیشه تست بنویس",
    "از این به بعد کامیت‌ها انگلیسی باشن", "/rule always write tests",
  ],
  stop: ["stop BIL-12", "pause bil-12", "please stop BIL-12 now", "BIL-12 رو متوقف کن"],
  go_on: ["resume BIL-12", "continue BIL-12", "go on with BIL-12", "BIL-12 رو ادامه بده"],
  talk: ["hi", "hello there", "Hello!", "thanks", "thank you", "سلام", "سلام خوبی؟", "good morning", "/talk what is Redis?"],
};

it("knows at least a hundred messages", () => {
  expect(Object.values(messages).flat().length).toBeGreaterThanOrEqual(100);
});

it.each(Object.entries(messages).flatMap(([intent, all]) => all.map((text) => [text, intent])))("%s: %s", (text, intent) => {
  expect(intentOf(text).intent).toBe(intent);
});

it("names the task and leaves the command out", () => {
  expect(intentOf("pause bil-12")).toMatchObject({ task: "BIL-12" });
  expect(intentOf("/plan the payment module").words).toBe("the payment module");
  // An unknown one can be the name of a skill.
  expect(intentOf("/reviewer look at this")).toMatchObject({ intent: "work", words: "/reviewer look at this" });
});

it("finds the word after a slash, and no path", () => {
  expect(wordAfterSlash("use /rev", 8)).toBe("rev");
  expect(wordAfterSlash("/", 1)).toBe("");
  expect(wordAfterSlash("look at src/api", 15)).toBeNull();
});

it("knows the project that the words begin with, and no other one", () => {
  const projects = ["billing", "billing-api", "web-app"].map((name) => ({ name }));
  const at = (text: string) => projectAtStart(text, projects)?.name ?? null;
  for (const text of ["In billing-api, fix it", "  in the project billing-api: fix it", "Billing-API: fix it", "در billing-api غلط رو درست کن", "توی پروژه billing-api، درستش کن"]) expect(at(text), text).toBe("billing-api");
  expect(at("in billing, fix it")).toBe("billing");
  for (const text of ["Fix it like in billing-api", "billing-api has a wrong title", "in billing-api-old, fix it", "Merge develop, also in web-app", "web-app", ""]) expect(at(text), text).toBeNull();
});

it("guesses whether a merge is asked for", () => {
  for (const text of ["Merge develop into this branch", "bring staging in", "استیجینگ رو مرج کن"]) expect(asksForMerge(text), text).toBe(true);
  for (const text of ["Fix the merged cells", "Open a pull request", "رنگ رو عوض کن"]) expect(asksForMerge(text), text).toBe(false);
});

it("takes no address, no tag and no kind of commit for the project that is meant, and none out of a list", () => {
  const projects = ["web-app", "web", "test", "api", "http", "docs", "mobile", "infra"].map((name) => ({ name }));
  const at = (text: string) => projectAtStart(text, projects)?.name ?? null;
  for (const text of ["web-app:8080 does not answer", "in web-app:8080 nothing answers", "در web-app:8080 چیزی نیست", "web:latest is old", "test:unit fails", "api::handler is slow", "http://localhost is down"]) expect(at(text), text).toBeNull();
  for (const text of ["test: cover the rounding", "docs: say how to start it", "Docs: say it"]) expect(at(text), text).toBeNull();
  expect(at("in test, cover the rounding")).toBe("test");
  expect(at("api: answer with 404")).toBe("api");
  expect(at("web-app:\nfix it")).toBe("web-app");
  for (const text of ["In web-app, mobile and infra the total is wrong", "in web-app, and in mobile, fix the total", "in web-app, mobile, fix it", "در web-app، mobile و infra جمع غلط است", "در web-app و mobile جمع غلط است"]) expect(at(text), text).toBeNull();
  // The name is only the next word here.
  expect(at("In web-app, mobile users see nothing")).toBe("web-app");
});
