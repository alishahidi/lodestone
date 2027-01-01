import { expect, it } from "vitest";
import { suggestWay, taskWay } from "./ways";

it("suggests the way that fits the size of the request", () => {
  expect(suggestWay("Implement authentication with OAuth")).toBe("plan");
  expect(suggestWay("Integrate Stripe")).toBe("plan");
  expect(suggestWay("Fix the typo in the invoice title")).toBe("quick");
  expect(suggestWay(`Show the due date in the list of invoices. ${"It has the format of the user's country. ".repeat(5)}`)).toBe("normal");
  expect(suggestWay("Rewrite the billing module")).toBe("plan");
  // One word in a small request makes no plan of it.
  for (const words of ["Fix the typo in the dashboard title", "Rename the module", "Make the integration test faster", "Correct the system time in the log"]) expect(suggestWay(words), words).toBe("quick");
  expect(suggestWay("Add a new authentication with Google")).toBe("plan");
  expect(suggestWay("- a\n- b\n- c\n- d\n- e\n- f")).toBe("plan");
  expect([taskWay("quick", false), taskWay("quick", true), taskWay("normal", true)]).toEqual(["quick", "quick_checked", "normal"]);
});

const large = [
  "replace the payment provider with Stripe everywhere",
  "Split the monolith into services",
  "rewrite the whole project",
  "Move everything from MySQL to Postgres",
  "Build a customer portal with login, invoices, payments and a dashboard for the whole system",
  "Add a mobile app for customers",
  "Port the backend from Python to Go",
  "Convert the whole codebase to TypeScript",
  "Make the app multi-tenant",
  "Implement the whole backend",
  "Can you rewrite the frontend in Svelte?",
  "fix: rewrite the whole auth module",
  "feat(billing): split the backend into services",
  "Replace Stripe with Paddle",
  "Replace jQuery with plain JavaScript everywhere",
  "Port the app from Flutter to React Native",
  "Upgrade Spring Boot 2 to 3 in every service",
  "I want a complete booking system with payments",
  "Make the app work on iOS and Android",
  "Switch the database to Postgres",
  "Rewrite the API in Go",
  "Redesign the app",
  "Add support for Postgres",
  "پنل ادمین با گزارش و کاربرها بساز",
  "مهاجرت از MySQL به PostgreSQL",
  "سیستم پرداخت رو کامل عوض کن",
  "kol e project ro be typescript bebar",
  "ye panel admin besaz",
  "تمام پروژه رو از صفر بازنویسی کن",
  "کل پروژه را به کاتلین تبدیل کن",
  "مونولیت رو به چند تا سرویس بشکن",
  "درگاه پرداخت رو همه جا با زرین‌پال عوض کن",
  "ماژول پرداخت رو بازنویسی کن",
  "یک اپ موبایل برای مشتری‌ها بساز",
  "همه‌ی کدها را از جاوا به گو ببر",
];

const small = [
  "fix the title of the dashboard",
  "Add a link to the dashboard",
  "Rewrite the error message of the login",
  "Replace the word bill with invoice in the title",
  "Move the button from the left to the right",
  "Move everything in the footer one pixel up",
  "Rename the module",
  "Change the database timeout to 30 seconds",
  "Change the database pool size to 20",
  "Switch the database connection to ssl",
  "Move the backend url to an env variable",
  "Move the app to the left",
  "Move the frontend port to the config",
  "Split the file into modules",
  "Break this function in two and put them into modules",
  "Make a web app manifest",
  "Add support for empty names",
  "Rewrite this function without the loop",
  "Write this function from scratch",
  "Integrate the new logo in the header",
  "Make the dashboard load faster",
  "Replace the old logo with the new one",
  "Convert utils.js to TypeScript",
  "fix(api): change the database timeout",
  "Change the database name in the settings",
  "Split the full name into first and last name",
  "Explain the whole project",
  "Should we split the monolith into services?",
  "Add a test for the rounding in RateService",
  "Update the Go version in the Dockerfile",
  "Show an error when the CSV file is empty",
  "Make the Django admin list sort by date",
  "Convert the date to UTC",
  "Fix the typo in the whole project",
  "Use the new logo everywhere",
  "عنوان داشبورد رو درست کن",
  "غلط املایی صفحه ورود را درست کن",
  "اسم دیتابیس رو عوض کن",
  "یک دکمه به داشبورد اضافه کن",
  "به پنل مدیریت یک ستون اضافه کن",
  "شمارش صفحه‌ها را از صفر شروع کن",
  "کل پروژه رو توضیح بده",
  "رنگ دکمه را در کل برنامه عوض کن",
  "متن پیام خطا رو بازنویسی کن",
  "این تابع رو از اول بنویس",
  "همه کدهای خطا رو ترجمه کن",
  "زمان انتظار دیتابیس رو به ۳۰ ثانیه تغییر بده",
  "onvane dashboard ro avaz kon",
  "ye dokme be dashboard ezafe kon",
];

it.each(large)("sees that it is large: %s", (words) => expect(suggestWay(words)).toBe("plan"));
it.each(small)("sees that it is small: %s", (words) => expect(suggestWay(words)).toBe("quick"));
