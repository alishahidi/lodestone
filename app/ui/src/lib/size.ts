import { plain } from "./intent";

/*
 * Whether a request is large, guessed by its words. A large one turns over or makes something that is more than one place. In doubt it
 * is small: a plan can still be chosen. Every row of the two tables below is one sort of large request.
 */

/** One of these words, with the forms of its plural. */
const any = (words: string) => String.raw`\b(?:${words})s?\b`;
/** What can stand after the thing that is meant. Any other word says that only a part of it is: "the database timeout". */
const end = String.raw`(?=$|\s*[.,;:!?)]|\s+(?:to|from|into|in|on|with|without|using|by|for|and|or|of|as|so|that|which|where|everywhere|please|again|now|work|completely)\b)`;
/** One place. When it stands before the thing, the place is meant and not the thing. */
const place = any("function|method|class|file|line|sentence|message|title|label|button|icon|logo|column|field|typo|comment|word|text|link|tests?|query|variable|constant|colou?r|timeout|port|url|name|version|number|image|picture|error");
/** So many letters at most, and none of `not` in them. */
const gap = (most: number, not: string) => String.raw`(?:(?!${not})[^.\n]){0,${most}}?`;

const turn = any("rewrite|redo|rebuild|refactor|restructure|redesign|rework|overhaul|modernize|convert|translate|port|move|migrate|switch|upgrade|transition");
const renew = any("rewrite|redo|rebuild|restructure|redesign|rework|overhaul");
const swap = any("replace|swap|exchange|switch|change|migrate|move");
const make = any("build|implement|create|write|develop|design|introduce|set up");
/** With "the" these speak of what is there: "make the dashboard faster". */
const add = String.raw`\b(?:make|add|need|want)\b(?!\s+the\b)`;

/** All of something. */
const scope = String.raw`\b(?:(?:whole|entire|complete)\s+(?:[\w-]+\s+){0,2}?(?:thing|project|app|application|system|code ?base|repo|repository|code|product|website|site|backend|frontend|module|service|library|platform|infrastructure|stack|database|api)|(?:every|each)\s+(?:service|module|project|repo|repository|app)|all\s+(?:of\s+)?(?:the\s+|our\s+|my\s+)?(?:code|services|modules|projects|repos|repositories|apps)|everything(?!\s+(?:in|on|under|inside)\b))${end}`;
/** What a project is or has only once. */
const thing = String.raw`\b(?:project|app|application|code ?base|monolith|back-?end|front-?end|website|platform|infrastructure|architecture)${end}`;
/** What a project stands on. */
const base = String.raw`\b(?:provider|database|framework|payment gateway|message (?:broker|queue)|build system|design system|orm)${end}`;
/** A part that is work for days. */
const part = String.raw`\b(?:module|system|service|platform|portal|marketplace|dashboard|architecture|engine|pipeline|integration|authentication|authorization|(?:admin|customer|user) (?:panel|area|console|portal)|(?:mobile|web|desktop|android|ios|native) app|online (?:shop|store)|(?:new|whole) (?:app|application|service|project))${end}`;
/** Well-known languages, frameworks, databases and services. To go from one to another is never one place. */
const tech = String.raw`(?:java|kotlin|python|go|golang|rust|php|ruby|scala|swift|elixir|typescript|javascript|node(?:\.?js)?|react(?: native)?|vue|angular|svelte|flutter|jquery|next\.?js|nuxt|django|flask|fastapi|rails|laravel|symfony|spring(?: boot)?|express|nestjs|quarkus|micronaut|\.net|mysql|postgres(?:ql)?|sqlite|mariadb|mongodb|oracle|redis|cassandra|dynamodb|elasticsearch|sql server|kafka|rabbitmq|nats|stripe|paddle|paypal|adyen|braintree|firebase|supabase|aws|azure|gcp|heroku|kubernetes|docker|maven|gradle|rest|graphql|grpc|soap)(?:\s*v?\d[\w.]*)?(?![\w-])`;
const many = String.raw`(?:micro-?)?services|modules|packages|apps`;
/** Nothing that only says where: "add a link to the dashboard" makes no dashboard. */
const where = String.raw`\b(?:to|in|on|for|of|from|at|with|into|by)\b|${place}`;

const english: [what: string, sign: string][] = [
  ["all of it is turned over", `${turn}${gap(40, place)}${scope}`],
  ["the app, or a whole side of it, is turned over", `${turn}${gap(20, where)}${thing}(?!\\s+to\\s+the\\s+(?:left|right|top|bottom)\\b)`],
  ["a part is made anew", `${renew}${gap(30, place)}${part}`],
  ["it is written in another language", `${renew}${gap(40, place)}\\bin\\s+${tech}`],
  ["what it stands on is exchanged", `${swap}${gap(30, place)}${base}${gap(40, place)}\\b(?:with|by|to|for|everywhere)\\b`],
  ["one well-known thing takes the place of another", String.raw`${any("replace|swap|exchange")}\s+(?:our\s+|the\s+)?${tech}\s+(?:with|by|for)\s+(?:\w+\s+)?${tech}`],
  ["it goes from one well-known thing to another", `\\b(?:${turn}|migration)${gap(40, place)}\\bfrom\\s+${tech}\\s+to\\s+(?:\\w+\\s+)?${tech}`],
  ["something is exchanged in all places", `${any("replace|swap|exchange")}\\s+(?:our\\s+|the\\s+)?${tech}${gap(40, place)}(?:\\beverywhere\\b|${scope})`],
  ["it is taken apart", `${any("split|break|divide|turn|carve")}${gap(20, place)}(?:${scope}|${thing}|${part})${gap(20, place)}\\b(?:into|in)\\b${gap(20, place)}\\b(?:${many})\\b`],
  ["it is taken apart into services", `${any("split|break|divide|carve")}${gap(40, place)}\\binto\\b${gap(20, place)}\\b(?:micro-?)?services\\b`],
  ["something large is made", `(?:${make}|${add})${gap(40, where)}${part}`],
  ["all of something is made", `${make}${gap(20, where)}${scope}`],
  ["it is made from scratch", `(?:${make}|${turn})${gap(40, place)}(?:${scope}|${thing}|${part})${gap(40, place)}\\bfrom scratch\\b`],
  ["another sort of thing can be used", String.raw`\bsupport for\s+(?:\w+\s+)?(?:${tech}|(?:multiple|several|many|other) \w+)`],
  ["something outside is connected", String.raw`\bintegrate\s+(?:with\s+)?(?:${tech}|${gap(30, where)}\b(?:provider|gateway|service|system|api|sso|oauth)${end})`],
  ["it is for many, or runs on more", String.raw`\bmulti-?\s?(?:tenant|tenancy|lingual|language|currency|region)\b|${thing}\s+work\s+on\b${gap(20, place)}\b(?:ios|android|windows|macos|linux|phones|tablets|mobile)\b`],
];

/** A Persian word with nothing but an ending. `\b` knows only Latin letters. */
const word = (words: string) => String.raw`(?:^|\s)(?:${words})(?:\s?(?:ها|های|هام|هامون|ی|یی|ای|مون|م))?(?=[\s،,.!؟?:]|$)`;
/** The same without an ending that leads on: "کدهای خطا" are only some of the code. */
const alone = (words: string) => String.raw`(?:^|\s)(?:${words})(?:\s?(?:ها|هام|هامون|مون|م))?(?=[\s،,.!؟?:]|$)`;
const faPlace = word("عنوان|اسم|نام|متن|رنگ|غلط|تایپو|آیکن|آیکون|دکمه|پیام|پورت|آدرس|لینک|ستون|تست|تابع|متد|کلاس|فایل|خط|فیلد|مقدار|زمان|اندازه|تعداد|نسخه|رمز|اتصال|تنظیمات|خطا|لوگو");
/** After one of these stands only where something is done. */
const faWhere = String.raw`(?:^|\s)(?:به|در|توی|تو|روی|داخل|برای)(?=\s)`;
/** Something, and no single place and no "to" or "in" before it. */
const free = (sign: string) => `^(?:(?!${faPlace}|${faWhere}).)*?${sign}`;
const faThing = "پروژه|برنامه|سیستم|کد|اپ|اپلیکیشن|سایت|وبسایت|سامانه|سرویس|ماژول|بک اند|بکند|فرانت اند|فرانت";
const faTurn = word("بازنویسی|بازطراحی|ریفکتور|تبدیل|منتقل|مهاجرت|ببر|ببریم|عوض|جایگزین|ترجمه|بنویس|بساز");
const faMake = word("بساز|بسازیم|بسازید|اضافه|پیاده سازی|پیاده|طراحی|ایجاد|بنویس|بنویسیم|راه بنداز|راه اندازی|میخوام|می خوام|میخواهم|لازم داریم");
const faBig = alone("(?:اپ|اپلیکیشن|برنامه) (?:موبایل|اندروید|ios|وب|دسکتاپ)|پورتال|پنل (?:ادمین|مدیریت|کاربری)|داشبورد|سیستم|سامانه|ماژول|احراز هویت|معماری|فروشگاه");
const faBase = alone("درگاه پرداخت|دیتابیس|پایگاه داده|فریم ورک|فریمورک|بیلد سیستم");

/** Persian has the verb at its end, so every sign of a row has to be there, in any order. */
const persian: [what: string, ...signs: string[]][] = [
  ["all of it is turned over", free(`${word("کل|تمام|همه|سراسر")}${alone(faThing)}`), faTurn],
  ["it is made anew from the start", free(word(faThing)), word("از صفر|از نو|از اول|از پایه"), word("بازنویسی|بنویس|بساز|پیاده سازی|طراحی")],
  ["a part is made anew", free(word(faThing)), word("بازنویسی|بازطراحی|ریفکتور")],
  ["a part is exchanged completely", free(word(faThing)), word("کامل|کاملا|به کلی"), word("عوض|تغییر|جایگزین")],
  ["what it stands on is exchanged", free(faBase), word("عوض|جایگزین|تغییر|ببر|منتقل|مهاجرت|تبدیل"), word("با|به|همه جا")],
  ["it goes from one well-known thing to another", String.raw`(?:^|\s)از\s+${tech}\s+به\s+${tech}`, word("مهاجرت|ببر|ببریم|منتقل|تبدیل|بازنویسی")],
  ["it is taken apart", free(word(`مونولیت|${faThing}`)), word("سرویس|میکروسرویس|ماژول"), word("بشکن|تقسیم|جدا|تبدیل")],
  ["something outside is connected", word("یکپارچه|یکپارچه سازی"), word("کن|کنید|کنیم")],
  ["something large is made", free(faBig), faMake],
];

/** Persian in Latin letters, word by word. The names of things stay as they are. */
const finglish: Record<string, string> = {
  kol: "کل", kole: "کل", tamam: "تمام", tamame: "تمام", tamome: "تمام", hame: "همه", hameye: "همه", ja: "جا",
  e: "", ye: "یک", yek: "یک", ro: "رو", ra: "را", be: "به", az: "از", ba: "با", va: "و", o: "و", dar: "در", tu: "تو", too: "تو", tuye: "توی", rooye: "روی", baraye: "برای", in: "این",
  project: "پروژه", proje: "پروژه", projeh: "پروژه", barname: "برنامه", system: "سیستم", sistem: "سیستم", module: "ماژول", site: "سایت", code: "کد", app: "اپ", service: "سرویس",
  backend: "بک اند", frontend: "فرانت اند", database: "دیتابیس", panel: "پنل", admin: "ادمین", modiriat: "مدیریت", dashboard: "داشبورد", mobile: "موبایل", forushgah: "فروشگاه",
  sefr: "صفر", no: "نو", aval: "اول", avval: "اول", kamel: "کامل", kamelan: "کاملا",
  kon: "کن", konid: "کنید", bebar: "ببر", benevis: "بنویس", besaz: "بساز", avaz: "عوض", ezafe: "اضافه", tabdil: "تبدیل", montaghel: "منتقل", baznevisi: "بازنویسی", taghir: "تغییر", taqir: "تغییر", jaygozin: "جایگزین", tarjome: "ترجمه", beshkan: "بشکن", taghsim: "تقسیم",
  onvan: "عنوان", onvane: "عنوان", esm: "اسم", esme: "اسم", matn: "متن", matne: "متن", rang: "رنگ", range: "رنگ", dokme: "دکمه", tabe: "تابع", khata: "خطا", file: "فایل",
};
/** Without one of these words it is no Persian. */
const isFinglish = /\b(kon|konid|ro|bebar|benevis|besaz|beshkan)\b/;
const toPersian = (said: string) => (isFinglish.test(said) ? plain(said.replace(/[a-z]+/g, (w) => finglish[w] ?? w)) : said);

/** It begins with the word for a small thing. */
const beginsSmall = /^\W*(?:please\s+)?(?:fix|correct|rename|remove|delete)\b/;
/** It only wants to know something. */
const asks = /^\W*(?:please\s+)?(?:explain|find|show|why|what|where|which|how|should|is|are|does|review)\b|(?:^|\s)(?:چرا|چطور|چگونه|کجا|آیا|توضیح|بگو|نشون بده|نشان بده)(?:\s|[؟?.!]|$)/;
/** "fix(api): " says what sort of commit it is, and nothing about the size. */
const kindOfCommit = /^[a-z]+(?:\([^)]*\))?!?:\s+/;

const inEnglish = english.map(([, sign]) => new RegExp(sign));
const inPersian = persian.map(([, ...signs]) => signs.map((sign) => new RegExp(sign)));

export function isLarge(request: string): boolean {
  const said = plain(request).replace(kindOfCommit, "");
  if (asks.test(said) || beginsSmall.test(said)) return false;
  const inFa = toPersian(said);
  return inEnglish.some((sign) => sign.test(said)) || inPersian.some((signs) => signs.every((sign) => sign.test(inFa)));
}
