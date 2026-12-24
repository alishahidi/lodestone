import { find, findAll } from "../dom";
import { isStill } from "../motion";
import { clamp } from "../numbers";
import { loosely, type Needle, paintNeedles, sheet, turn } from "./needles";
import { type Box, boxOn, type Canvas, type Scene, stage, wake } from "./stage";

/** A way from one piece to the next. A flat one leaves and arrives sideways. */
interface Way {
  from: [x: number, y: number];
  to: [x: number, y: number];
  isFlat?: boolean;
}

/** A point of a way, how far along it is, and where the way goes on from there. */
interface Step {
  x: number;
  y: number;
  along: number;
  angle: number;
}

/** A filing, and the step of a way that is nearest to it. */
interface StreamNeedle extends Needle {
  way: number;
  step: Step;
  /** How near it is to that way, 0 to 1. */
  nearness: number;
}

const STEPS = 36;

function stepsOf({ from, to, isFlat }: Way): Step[] {
  const middle = isFlat ? (from[0] + to[0]) / 2 : (from[1] + to[1]) / 2;
  const [bend, bendBack] = isFlat
    ? [[middle, from[1]] as const, [middle, to[1]] as const]
    : [[from[0], middle] as const, [to[0], middle] as const];
  const at = (t: number, axis: 0 | 1) => {
    const rest = 1 - t;
    return (
      rest ** 3 * from[axis] + 3 * rest * rest * t * bend[axis] + 3 * rest * t * t * bendBack[axis] + t ** 3 * to[axis]
    );
  };
  return Array.from({ length: STEPS }, (_, i) => {
    const along = i / STEPS;
    const next = (i + 1) / STEPS;
    const [x, y] = [at(along, 0), at(along, 1)];
    return { x, y, along, angle: Math.atan2(at(next, 1) - y, at(next, 0) - x) };
  });
}

interface Look {
  /** How wide a stream is. */
  width: number;
  /** Whether loose filings lie everywhere, or only along the ways. */
  isEverywhere: boolean;
}

/** Loose filings line up between two pieces, so that the eye sees what leads to what. */
function streams(name: string, waysOn: (canvas: Canvas) => Way[], { width, isEverywhere }: Look) {
  /** How far each stream has come, 0 to 1. One that has not begun is not there. */
  const reached = new Map<number, number>();
  const scene = stage(name, (canvas) => {
    let ways: Step[][] = [];
    let needles: StreamNeedle[] = [];
    const nearest = (x: number, y: number) => {
      let way = 0;
      let step = ways[0]?.[0];
      // Squares are enough to compare, and this runs for every filing with every step.
      let square = Infinity;
      ways.forEach((steps, i) => {
        for (const candidate of steps) {
          const next = (x - candidate.x) ** 2 + (y - candidate.y) ** 2;
          if (next >= square) continue;
          way = i;
          step = candidate;
          square = next;
        }
      });
      return { way, step, distance: Math.sqrt(square), nearness: Math.exp(-square / width ** 2) };
    };
    const shownAt = (x: number, y: number) => {
      const { distance, nearness } = nearest(x, y);
      if (!isEverywhere) return clamp(1.4 - distance / (width * 1.5));
      return Math.max(nearness, 0.75 * clamp(Math.min(y, canvas.height - y) / 50));
    };
    return {
      fit() {
        ways = waysOn(canvas).map(stepsOf);
        needles = sheet(canvas, 13, shownAt).flatMap((needle) => {
          const { way, step, nearness } = nearest(needle.x, needle.y);
          return step ? [{ ...needle, way, step, nearness }] : [];
        });
      },
      move(seconds) {
        for (const [way, share] of reached) reached.set(way, isStill() ? 1 : Math.min(1, share + seconds / 0.8));
        for (const needle of needles) {
          const isReached = (reached.get(needle.way) ?? -1) >= needle.step.along;
          const pull = isReached ? needle.nearness : 0;
          const isPulled = pull > 0.08;
          const angle = isPulled ? loosely(needle, needle.step.angle, 0.4 * (1 - pull)) : needle.home;
          turn(needle, angle, isPulled ? 0.35 + 0.65 * pull : 0, seconds * 1.4);
          needle.isTinted = pull > 0.2;
        }
      },
      paint() {
        paintNeedles(canvas, needles, 8);
      },
    };
  });
  return scene && { scene, reached };
}

/** Lets the streams begin one after the other, each when the piece that it leads to is in view. */
function flow({ scene, reached }: { scene: Scene; reached: Map<number, number> }, pieces: readonly Element[]): void {
  let next = 0;
  let inView = 0;
  let timer = 0;
  const go = () => {
    timer = 0;
    if (next >= inView) return;
    reached.set(next, 0.01);
    pieces.forEach((piece, i) => piece.classList.toggle("lit", i === next));
    next++;
    wake(scene, 2400);
    timer = window.setTimeout(go, isStill() ? 0 : 620);
  };
  const watcher = new IntersectionObserver(
    (entries) => {
      for (const { target, isIntersecting } of entries) {
        if (isIntersecting) inView = Math.max(inView, pieces.indexOf(target) + 1);
      }
      if (timer === 0) go();
    },
    { rootMargin: "0px 0px -18% 0px" },
  );
  pieces.forEach((piece) => {
    watcher.observe(piece);
  });
}

const middleX = (box: Box) => (box.left + box.right) / 2;
const middleY = (box: Box) => (box.top + box.bottom) / 2;

/** From the request to its questions, to the plan, and on to the next section. */
export function startPlanStream(): void {
  const request = find("[data-request]");
  const questions = find("[data-questions]");
  const plan = find("[data-plan]");
  const approval = find("[data-plan-side]");
  if (!request || !questions || !plan || !approval) return;
  const waysOn = (canvas: Canvas): Way[] => {
    const [from, middle, to] = [boxOn(canvas, request), boxOn(canvas, questions), boxOn(canvas, plan)];
    const isNarrow = middle.top > from.bottom;
    const x = middleX(to);
    return [
      isNarrow
        ? { from: [middleX(from), from.bottom], to: [middleX(middle), middle.top] }
        : { from: [from.right, middleY(from)], to: [middle.left, middleY(middle)], isFlat: true },
      { from: [middleX(middle), middle.bottom], to: [isNarrow ? x : middleX(middle), to.top] },
      { from: [x, to.bottom], to: [x, canvas.height] },
    ];
  };
  const found = streams("plan", waysOn, { width: 26, isEverywhere: false });
  if (found) flow(found, [questions, plan, approval]);
}

/** Through the messages of the conversation, one after the other. */
export function startTalkStream(): void {
  const messages = findAll("[data-message]").flatMap((message) => {
    const piece = find(".cut", message);
    return piece ? [{ message, piece }] : [];
  });
  const last = messages.at(-1);
  if (!last) return;
  const waysOn = (canvas: Canvas): Way[] => {
    const ways = messages.slice(1).map(({ message, piece }, i): Way => {
      const from = boxOn(canvas, (messages[i] ?? last).piece);
      const to = boxOn(canvas, piece);
      if (to.left > from.right) return { from: [from.right, middleY(from)], to: [to.left, middleY(to)], isFlat: true };
      // The last one is wide: its words stand beside its piece and not above it.
      const top = piece === last.piece ? to.top : boxOn(canvas, message).top;
      return { from: [middleX(from), from.bottom], to: [middleX(to), top] };
    });
    const end = boxOn(canvas, last.piece);
    return [...ways, { from: [middleX(end), end.bottom], to: [middleX(end), canvas.height] }];
  };
  const found = streams("talk", waysOn, { width: 25, isEverywhere: true });
  if (found) flow(found, [...messages.slice(1).map(({ message }) => message), last.piece]);
}
