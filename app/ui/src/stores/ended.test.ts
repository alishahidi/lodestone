import { beforeEach, expect, it, vi } from "vitest";

const load = async () => {
  vi.resetModules();
  return (await import("./ended")).useEndedStore;
};
beforeEach(() => localStorage.clear());

it("remembers what was seen and closed after the app was closed", async () => {
  const store = await load();
  store.getState().see("t1 5");
  store.getState().see("t1 5");
  store.getState().close(["t2 6"]);
  const { seen, closed } = (await load()).getState();
  expect([seen, closed]).toEqual([["t1 5"], ["t2 6"]]);
});

it("does not grow for ever, and forgets the oldest", async () => {
  const store = await load();
  for (let n = 0; n < 400; n += 1) store.getState().see(`t${n} 1`);
  const { seen } = (await load()).getState();
  expect(seen).toHaveLength(300);
  expect(seen.at(-1)).toBe("t399 1");
});

it("begins anew when what is kept cannot be read", async () => {
  for (const broken of ["{", "null", '{"seen":3,"closed":[1]}']) {
    localStorage.setItem("lodestone.endedTasks", broken);
    const { seen, closed } = (await load()).getState();
    expect([seen, closed]).toEqual([[], []]);
  }
});
