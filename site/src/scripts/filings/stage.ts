import { find } from "../dom";
import { isCalm, isStill, onMotionChange } from "../motion";

/** A canvas as large as its place on the page, in the pixels of the page. */
export interface Canvas {
  element: HTMLCanvasElement;
  pen: CanvasRenderingContext2D;
  width: number;
  height: number;
  /** The colours of its section, as "r,g,b". */
  ink: string;
  tint: string;
}

/** What is drawn on a canvas. */
export interface Drawing {
  /** Lays everything out again for the size of the canvas. */
  fit: () => void;
  /** Moves on by some seconds. */
  move: (seconds: number) => void;
  paint: () => void;
  /** Goes on until somebody stops it. The others settle and then rest. */
  neverRests?: boolean;
}

export interface Scene {
  canvas: Canvas;
  drawing: Drawing;
  isSeen: boolean;
  /** Its place has changed since it was laid out, or it never was. */
  isStale: boolean;
  /** Until when it moves, on the clock of the page. */
  until: number;
}

const SETTLE_MS = 2600;
const scenes: Scene[] = [];
let request = 0;
let last = 0;

function isBusy(scene: Scene, now: number): boolean {
  return scene.isSeen && (now < scene.until || (scene.drawing.neverRests === true && !isStill()));
}

function loop(now: number): void {
  request = 0;
  const seconds = Math.min(0.05, (now - last) / 1000 || 0.016);
  last = now;
  const busy = scenes.filter((scene) => isBusy(scene, now));
  for (const { drawing } of busy) {
    drawing.move(seconds);
    drawing.paint();
  }
  if (busy.length > 0 && !isCalm()) request = requestAnimationFrame(loop);
}

/** Lets a scene move for a while. When nothing may move, it is shown as it looks at the end. */
export function wake(scene: Scene | null, ms = SETTLE_MS): void {
  if (!scene || scene.canvas.width === 0) return;
  if (isStill()) {
    for (let i = 0; i < 70; i++) scene.drawing.move(0.05);
    scene.drawing.paint();
    return;
  }
  scene.until = performance.now() + ms;
  if (request === 0) {
    last = performance.now();
    request = requestAnimationFrame(loop);
  }
}

/** Lays a scene out for its place. It is a lot of work, so it waits until the scene comes into view. */
function layOut(scene: Scene): void {
  const { canvas, drawing } = scene;
  const { element, pen } = canvas;
  const { clientWidth: width, clientHeight: height } = element;
  if (width === 0) return;
  scene.isStale = false;
  const density = Math.min(2, devicePixelRatio || 1);
  element.width = width * density;
  element.height = height * density;
  pen.setTransform(density, 0, 0, density, 0, 0);
  const style = getComputedStyle(element);
  Object.assign(canvas, {
    width,
    height,
    ink: style.getPropertyValue("--ink").trim(),
    tint: style.getPropertyValue("--tint").trim(),
  });
  drawing.fit();
}

const watcher = new IntersectionObserver(
  (entries) => {
    for (const { target, isIntersecting } of entries) {
      const scene = scenes.find(({ canvas }) => canvas.element === target);
      if (!scene) continue;
      scene.isSeen = isIntersecting;
      if (!isIntersecting) continue;
      if (scene.isStale) layOut(scene);
      wake(scene);
    }
  },
  { rootMargin: "80px" },
);

/** Puts a drawing on the canvas of that name. Null when the page has no such canvas. */
export function stage(name: string, draw: (canvas: Canvas) => Drawing): Scene | null {
  const element = find<HTMLCanvasElement>(`[data-scene="${name}"]`);
  const pen = element?.getContext("2d");
  if (!element || !pen) return null;
  const canvas: Canvas = { element, pen, width: 0, height: 0, ink: "", tint: "" };
  const scene: Scene = { canvas, drawing: draw(canvas), isSeen: false, isStale: true, until: 0 };
  scenes.push(scene);
  watcher.observe(element);
  return scene;
}

/** Keeps all scenes right when the page gets another size, its fonts arrive, or motion is stopped. */
export function startStage(): void {
  const refit = () => {
    for (const scene of scenes) {
      scene.isStale = true;
      if (!scene.isSeen) continue;
      layOut(scene);
      wake(scene);
    }
  };
  let timer = 0;
  new ResizeObserver(() => {
    clearTimeout(timer);
    timer = window.setTimeout(refit, 120);
  }).observe(document.body);
  void document.fonts.ready.then(refit);
  onMotionChange(() => {
    for (const scene of scenes) {
      // Stopped by the visitor: it stays as it is at this moment.
      if (isStill() && !isCalm()) scene.until = 0;
      else if (scene.isSeen) wake(scene);
    }
  });
}

/** A box on a canvas, in its pixels. */
export interface Box {
  left: number;
  top: number;
  right: number;
  bottom: number;
  width: number;
}

/** Where an element of the page is on a canvas. */
export function boxOn(canvas: Canvas, element: Element): Box {
  const origin = canvas.element.getBoundingClientRect();
  const { left, top, right, bottom, width } = element.getBoundingClientRect();
  return {
    left: left - origin.left,
    top: top - origin.top,
    right: right - origin.left,
    bottom: bottom - origin.top,
    width,
  };
}

/** How far a point is from a box, 0 inside of it. */
export const distanceTo = (box: Box, x: number, y: number): number =>
  Math.hypot(Math.max(box.left - x, 0, x - box.right), Math.max(box.top - y, 0, y - box.bottom));
