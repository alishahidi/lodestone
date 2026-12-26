import { isLessMotion } from "./motionChoice";

/** Movements that CSS cannot do: of what goes away, and of what changes its place. The lengths are tokens. */

/** Whether nothing may move: the user or the computer asks for less motion, or this is no real browser. */
const isCalm = () => typeof Element.prototype.animate !== "function" || isLessMotion();

const token = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
const timing = (name: "--quick" | "--calm"): KeyframeAnimationOptions => ({ duration: parseFloat(token(name)) || 0, easing: token("--ease") || "ease" });

const frame = () => document.querySelector<HTMLElement>(".app");

/** A picture of an element where it is now. Nobody can press it, and no screen reader finds it. */
function pictureOf(el: HTMLElement): HTMLElement {
  const { left, top, width, height } = el.getBoundingClientRect();
  const copy = el.cloneNode(true) as HTMLElement;
  // What is typed is no part of a copy.
  const [from, to] = [el, copy].map((e) => [...e.querySelectorAll<HTMLInputElement>("input,textarea")]) as [HTMLInputElement[], HTMLInputElement[]];
  from.forEach((field, i) => (to[i]!.value = field.value));
  for (const e of [copy, ...copy.querySelectorAll("*")]) for (const name of ["id", "role", "name", "data-state", "data-move", "aria-label"]) e.removeAttribute(name);
  copy.inert = true;
  copy.setAttribute("aria-hidden", "true");
  copy.dataset.picture = "";
  Object.assign(copy.style, { position: "fixed", inset: "auto", left: `${left}px`, top: `${top}px`, width: `${width}px`, height: `${height}px`, margin: "0", maxHeight: "none", maxWidth: "none", pointerEvents: "none", animation: "none" });
  return copy;
}

function play(picture: HTMLElement, frames: Keyframe[], how: KeyframeAnimationOptions, then?: () => void) {
  frame()?.append(picture);
  const end = () => (picture.remove(), then?.());
  picture.animate(frames, how).finished.then(end, end);
}

/** Lets something fade that React takes away now. Call it while it is still there. */
export function fadeAway(el: HTMLElement | null, shift = "0 -4px"): void {
  if (!el?.isConnected || isCalm()) return;
  play(pictureOf(el), [{ opacity: 1 }, { opacity: 0, translate: shift }], timing("--quick"));
}

/** Where each `data-move` below an element is, and pictures of those that go. */
export interface Places {
  at: Map<string, DOMRect>;
  gone: HTMLElement[];
}

/** With more of them the measuring would be felt. */
const MOST = 150;
const all = (box: HTMLElement) => [...box.querySelectorAll<HTMLElement>("[data-move]")];
const isSeen = (r: DOMRect) => r.bottom > 0 && r.top < innerHeight && r.width > 0;

/** Call it before the change. Nothing when nothing may move, or when there is too much of it. */
export function placesOf(box: HTMLElement | null, stay: ReadonlySet<string>): Places | null {
  if (!box || isCalm()) return null;
  const els = all(box);
  if (els.length > MOST) return null;
  const at = new Map(els.map((el) => [el.dataset.move!, el.getBoundingClientRect()]));
  const gone = els.filter((el) => !stay.has(el.dataset.move!) && isSeen(at.get(el.dataset.move!)!));
  return { at, gone: gone.map(pictureOf) };
}

/** Call it after the change: what is new fades in, what moved slides to its place, what went fades. */
export function moveFrom(box: HTMLElement | null, { at, gone }: Places): void {
  const [quick, calm] = [timing("--quick"), timing("--calm")];
  gone.forEach((picture) => play(picture, [{ opacity: 1 }, { opacity: 0 }], quick));
  if (!box) return;
  for (const el of all(box)) {
    const now = el.getBoundingClientRect();
    const before = at.get(el.dataset.move!);
    if (!before) {
      if (isSeen(now)) el.animate([{ opacity: 0 }, { opacity: 1 }], quick);
      continue;
    }
    const [x, y] = [before.left - now.left, before.top - now.top];
    if ((Math.abs(x) < 1 && Math.abs(y) < 1) || (!isSeen(before) && !isSeen(now))) continue;
    if (Math.abs(x) < 1) {
      el.animate([{ translate: `0 ${y}px` }, { translate: "0 0" }], calm);
      continue;
    }
    // Into another column: each column cuts off what leaves it, so a picture goes over all of them.
    const picture = pictureOf(el);
    el.style.opacity = "0";
    play(picture, [{ translate: `${x}px ${y}px` }, { translate: "0 0" }], calm, () => (el.style.opacity = ""));
  }
}
