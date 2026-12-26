import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { followMotion, isLessMotion, readMotion, setMotion } from "./motionChoice";

let system = false;
let tell: () => void = () => {};

beforeEach(() => {
  localStorage.clear();
  system = true;
  vi.stubGlobal("matchMedia", () => ({
    get matches() {
      return system;
    },
    addEventListener: (_: string, listener: () => void) => (tell = listener),
    removeEventListener: () => (tell = () => {}),
  }));
});
afterEach(() => vi.unstubAllGlobals());

it("follows the computer until the user chooses", () => {
  const stop = followMotion();
  expect(isLessMotion()).toBe(true);
  system = false;
  tell();
  expect(isLessMotion()).toBe(false);
  setMotion("less");
  expect(isLessMotion()).toBe(true);
  stop();
});

it("keeps full motion on a computer that asks for less", () => {
  setMotion("full");
  followMotion();
  expect(readMotion()).toBe("full");
  expect(isLessMotion()).toBe(false);
  localStorage.setItem("lodestone.motion", "nonsense");
  expect(readMotion()).toBe("system");
});
