import type { TaskWay } from "@/bindings";
import { plain } from "./intent";

/** The ways in which a request can be done, the one with the least around it first. */
export type Way = "quick" | "normal" | "plan";

/** What each button says, and what comes of it. A plan has another word where one is begun already. */
export const ways: Record<Way, { button: string; what: string }> = {
  quick: { button: "Do it now", what: "One session at once. No plan and no review." },
  normal: { button: "As one task", what: "One task with your checks and a review." },
  plan: { button: "Plan it", what: "Lodestone first says how big it is. You approve the tasks." },
};

/** All of a project, and not one place in it. A word after it can say that only its title or its tests are meant. */
const whole = String.raw`((whole|entire|complete) (thing|project|app|application|system|code ?base|repo|repository|code|product|website|site|backend|frontend)|everything(?! (in|on|under|inside)\b)|all (of )?(the|our|my) (code|services|modules)|code ?base|monolith|backend|back-end|frontend|front-end)\b(?! (tests?|titles?|names?|icons?|buttons?|texts?|logs?))`;
/** What a project stands on. To take another one touches many places. */
const base = String.raw`(provider|database|framework|payment gateway|message broker|build system|design system|orm)\b(?! (names?|urls?|ports?|titles?|texts?|icons?|passwords?|settings?))`;
/** Words between a verb and what is made. After "to" or "in" comes only the place where something small is done. */
const between = String.raw`(?:(?!\b(to|in|on|for|of|from|at|with|into|by)\b).){0,30}`;
/** A word alone says nothing: "dashboard" can be the title where a letter is wrong. */
const small = String.raw`(?! (tests?|titles?|names?|page|button|time|text|icon|link|faster|smaller|shorter)\b)`;

/** So much is turned over that the first word of the request does not make it small. */
const turnsOver = [
  String.raw`\b(rewrite|redo|rebuild|refactor|restructure|redesign|modernize|convert|translate|port|move|migrate|switch)\b.{0,20}\b${whole}`,
  String.raw`\b(replace|change|swap|switch|exchange|migrate)\b.{0,30}\b${base}.{0,40}\b(with|by|to|for|everywhere)\b`,
  String.raw`\b(split|break|divide|turn)\b.{0,40}\b(into|in)\b.{0,20}\b((micro-?)?services|modules|packages|apps)\b`,
].map((sign) => new RegExp(sign, "i"));

/** Something large is made, unless the request begins with the word for a small thing. */
const isNew = [
  String.raw`\b(from scratch|redesign|migrate|integrate)\b`,
  String.raw`\brewrite\b(?!.{0,30}\b(messages?|texts?|sentences?|titles?|comments?|words?|lines?|labels?|paragraphs?|readme|query|docs?)\b)`,
  String.raw`\bmulti-?\s?(tenant|tenancy|language|region)\b`,
  String.raw`\b(build|implement|create|write|develop)\b.{0,20}\b(whole|entire) \w+`,
  String.raw`\b(build|implement|create|make|write|develop|design|introduce|set up|add)\b${between}\b(module|system|architecture|integration|dashboard|authentication|portal|marketplace|support for|(mobile|web|desktop|android|ios) app|(new|whole) (app|service|project))\b${small}`,
].map((sign) => new RegExp(sign, "i"));

/** It begins with the word for a small thing. */
const beginsSmall = /^\W*(please\s+)?(fix|correct|rename|move|remove|delete)\b/i;
/** It only wants to know something. */
const asks = /^\W*(please\s+)?(explain|find|show|why|what|where|which|how|should|is|are|does|review)\b|(^|\s)(چرا|چطور|چگونه|کجا|آیا|توضیح|بگو|نشون بده|نشان بده)(\s|[؟?.!]|$)/i;

/** A Persian word with nothing but an ending. `\b` knows only Latin letters. */
const word = (words: string) => String.raw`(?:^|\s)(?:${words})(?:\s?(?:ها|های|هام|هامون|ی|یی|مون|م))?(?=[\s،,.!؟?:]|$)`;
const all = (...signs: string[]) => signs.map((sign) => new RegExp(sign));
const turns = word("بازنویسی|بازطراحی|ریفکتور|تبدیل|منتقل|مهاجرت|ببر|عوض|جایگزین|ترجمه|بنویس|بساز");
const makes = word("بساز|بسازیم|اضافه|پیاده سازی|طراحی|ایجاد|بنویس|راه بنداز|راه اندازی");
const stands = word("درگاه پرداخت|دیتابیس|پایگاه داده|فریم ورک|فریمورک|بیلد سیستم");
/** The same in Persian, where the verb stands last. Every sign of a row has to be there. */
const persian: RegExp[][] = [
  all(`${word("کل|تمام|همه|سراسر")}(?:\\s\\S+)?${word("پروژه|برنامه|سیستم|کد|اپ|اپلیکیشن|سایت|سامانه|سرویس|ماژول|بک اند|فرانت اند")}`, turns),
  all(word("از صفر|از نو|از اول"), word("بازنویسی|بنویس|بساز|پیاده سازی|طراحی")),
  all(word("مونولیت|پروژه|برنامه|بک اند"), word("سرویس|میکروسرویس|ماژول"), word("بشکن|تقسیم|جدا|تبدیل")),
  all(word("ماژول|سیستم|سرویس|معماری|بک اند|فرانت اند|پروژه|برنامه"), word("بازنویسی|بازطراحی|ریفکتور")),
  all(stands, word("عوض|جایگزین|تغییر|ببر|منتقل|مهاجرت|تبدیل"), word("با|به|همه جا")),
  all(word("یکپارچه|یکپارچه سازی"), word("کن|کنید|کنیم")),
  // After "to" or "in" stands only the place where something small is made.
  all(`(?:^|(?:^|\\s)(?!(?:به|در|توی|تو|روی|از|برای)\\s)\\S+)${word("اپ موبایل|اپلیکیشن موبایل|برنامه موبایل|پورتال|پنل مدیریت|داشبورد|سیستم|ماژول|احراز هویت|معماری|فروشگاه")}`, makes),
];
/** One small thing, wherever it stands. */
const persianSmall = new RegExp(word("عنوان|اسم|نام|متن|رنگ|غلط|تایپو|آیکن|آیکون|دکمه|پیام|پورت|آدرس|لینک|ستون|تست"));

function isLarge(text: string): boolean {
  const said = plain(text);
  if (asks.test(said)) return false;
  if (turnsOver.some((sign) => sign.test(said))) return true;
  if (!beginsSmall.test(said) && isNew.some((sign) => sign.test(said))) return true;
  return !persianSmall.test(said) && persian.some((signs) => signs.every((sign) => sign.test(said)));
}

/** The way that fits a request by its look. It costs nothing, and the user decides. */
export function suggestWay(request: string): Way {
  const text = request.trim();
  const points = text.split("\n").filter((l) => /^\s*([-*]|\d+[.)])\s/.test(l)).length;
  if (isLarge(text) || text.length > 700 || points > 5) return "plan";
  return text.length <= 160 && points <= 1 ? "quick" : "normal";
}

/** What the backend calls it. */
export const taskWay = (way: Exclude<Way, "plan">, withChecks: boolean): TaskWay => (way === "quick" && withChecks ? "quick_checked" : way);
