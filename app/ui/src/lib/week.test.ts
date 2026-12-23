import { expect, it } from "vitest";
import { weekFrom, weekName, weekOf, weekTitle } from "./week";

const at = (...parts: [number, number, number, number?]) => new Date(...parts).getTime();

it("begins on Monday and ends before the next one", () => {
  // Thursday, 24 December 2026.
  const week = weekOf(at(2026, 11, 24, 15));
  expect(week).toEqual({ from: at(2026, 11, 21), until: at(2026, 11, 28) });
  expect(weekOf(at(2026, 11, 27, 23))).toEqual(week);
  expect(weekOf(week.from, -1)).toEqual({ from: at(2026, 11, 14), until: week.from });
  expect(weekTitle(week, at(2026, 11, 24))).toBe("Week of 21 Dec");
  expect(weekTitle(week, at(2027, 0, 4))).toBe("Week of 21 Dec 2026");
});

it("steps over the days when the clock changes", () => {
  let week = weekOf(at(2026, 0, 1));
  for (let i = 0; i < 60; i++) {
    const next = weekOf(week.from, 1);
    expect(next.from).toBe(week.until);
    expect(new Date(next.from).getDay()).toBe(1);
    week = next;
  }
});

it("reads the week of an address, and is this week for anything else", () => {
  const now = at(2026, 11, 24, 15);
  const before = weekOf(now, -3);
  expect(weekFrom(weekName(before), now)).toEqual(before);
  // Any day of the week will do.
  expect(weekFrom("2026-12-16", now)).toEqual(weekOf(now, -1));
  for (const other of [null, "", "soon", "2027-02-01", "9999-99-99"]) expect(weekFrom(other, now)).toEqual(weekOf(now));
});
