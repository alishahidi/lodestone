import { find, findAll, setStatus } from "../dom";
import { isLogoOpen } from "../filings/hero";
import { isCalm, isStill, onMotionChange } from "../motion";

const STEP_MS = 750;
/** The line after which the first task asks. */
const ASKS_AFTER = 7;
/** How many steps the checks take before a task is done. */
const CHECK_STEPS = 3;

type Answer = "yes" | "no";

/** One task at work. Its lines come one by one, until it asks or ends. */
class Run {
  readonly element: HTMLElement;
  readonly question: HTMLElement | null;
  private readonly log: HTMLElement;
  private readonly status: HTMLElement;
  private readonly end: HTMLElement;
  private readonly lines: HTMLElement[];
  private readonly first: number;
  private shown: number;
  private checked = 0;
  private ticks: number;
  private answer: Answer | null = null;

  constructor(element: HTMLElement, parts: { log: HTMLElement; status: HTMLElement; end: HTMLElement }, order: number) {
    this.element = element;
    this.log = parts.log;
    this.status = parts.status;
    this.end = parts.end;
    this.question = find("[data-run-question]", element);
    this.lines = findAll("li", parts.log);
    this.first = Number(element.dataset["run"]);
    this.shown = this.first;
    this.ticks = order;
  }

  get isAsking(): boolean {
    return this.question !== null && this.answer === null && this.shown === ASKS_AFTER;
  }

  /** The lines that belong to the answer. Before there is one, those of a yes. */
  private get story(): HTMLElement[] {
    return this.lines.filter(({ dataset }) => (dataset["after"] ?? this.answer ?? "yes") === (this.answer ?? "yes"));
  }

  show(): void {
    const story = this.story;
    const isOver = this.shown >= story.length;
    const isDone = this.checked >= CHECK_STEPS;
    const isRefused = this.answer === "no";
    for (const line of this.lines) {
      const place = story.indexOf(line);
      line.hidden = place < 0 || place >= this.shown;
    }
    if (this.question) this.question.hidden = !this.isAsking;
    if (!isOver || this.isAsking) setStatus(this.status, "run", "in progress");
    else if (isRefused) setStatus(this.status, "human", "needs human");
    else if (isDone) setStatus(this.status, "done", "done");
    else setStatus(this.status, "verify", "verifying");
    this.end.hidden = !(isOver && (isDone || isRefused));
    this.end.textContent = isRefused ? "It could not go on without it." : "Done, in your folder.";
    queueMicrotask(() => {
      this.log.scrollTop = this.log.scrollHeight;
    });
  }

  /** Goes on by one step, every second time it is asked to. */
  step(): void {
    if (this.isAsking || this.checked >= CHECK_STEPS || this.answer === "no") return;
    this.ticks++;
    if (this.ticks % 2 === 1) return;
    if (this.shown < this.story.length) this.shown++;
    else this.checked++;
    this.show();
  }

  /** Begins again, when nobody has answered it. */
  restart(): void {
    if (this.answer !== null) return;
    this.shown = this.first;
    this.checked = 0;
    this.show();
  }

  /** Shows how it ends, or its question when nobody answered it. */
  finish(): void {
    this.shown = this.question && this.answer === null ? ASKS_AFTER : this.story.length;
    this.checked = CHECK_STEPS;
    this.show();
  }

  reply(answer: Answer): void {
    this.answer = answer;
    this.checked = 0;
    if (answer === "yes" && !isStill()) {
      this.shown = ASKS_AFTER + 1;
      this.show();
    } else this.finish();
  }
}

/** Live: three tasks at work, and one of them asks. */
export function startLive(): void {
  const live = find("[data-live]");
  const told = find("[data-live-told]");
  if (!live || !told) return;
  let isSeen = false;
  let isTold = false;

  const runs = findAll("[data-run]", live).flatMap((element, order) => {
    const log = find(".log", element);
    const status = find("[data-run-status]", element);
    const end = find("[data-run-end]", element);
    return log && status && end ? [new Run(element, { log, status, end }, order)] : [];
  });
  const tellQuestion = () => {
    if (isTold || !isSeen || !runs.some(({ isAsking }) => isAsking)) return;
    isTold = true;
    told.textContent = "In the example, BIL-32 asks to run docker compose up -d. You can allow it once or deny it.";
  };
  for (const run of runs) {
    if (isCalm()) run.finish();
    else run.show();
    for (const button of findAll("[data-run-answer]", run.element)) {
      button.addEventListener("click", () => {
        const isAllowed = button.dataset["runAnswer"] === "yes";
        run.reply(isAllowed ? "yes" : "no");
        told.textContent = isAllowed ? "Allowed. BIL-32 goes on." : "Denied. BIL-32 stops and needs you.";
        run.element.focus({ preventScroll: true });
      });
    }
  }
  let wasCalm = isCalm();
  onMotionChange(() => {
    if (isCalm()) for (const run of runs) run.finish();
    // They stood at their end, so there is nothing left to move.
    else if (wasCalm) for (const run of runs) run.restart();
    wasCalm = isCalm();
  });
  new IntersectionObserver((entries) => {
    isSeen = entries.at(-1)?.isIntersecting ?? false;
    tellQuestion();
  }).observe(live);
  setInterval(() => {
    if (isStill() || !isSeen || document.hidden || !isLogoOpen()) return;
    for (const run of runs) run.step();
    tellQuestion();
  }, STEP_MS);
}
