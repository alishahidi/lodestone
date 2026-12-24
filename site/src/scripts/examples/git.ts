import type { AppWord, SignWord } from "../../components/app/words";
import { find, findParts, setStatus, setWord, textElement } from "../dom";

type Step = "open" | "out" | "committed" | "merged" | "pushed";

interface Fact {
  /** Whether it waits for the user. */
  waits?: boolean;
  text: AppWord;
}

/** How git stands at one step of the example, and what can be done there. */
interface State {
  facts: readonly Fact[];
  /** The next step. Its second click says it again, because others would see it. */
  next?: { word: AppWord; sure: AppWord; leadsTo: Step };
  /** What stands in the place of the changed files. */
  empty?: string;
  back?: { text: string; word: SignWord; leadsTo: Step };
}

const title = "Fix the rate when an invoice is issued";
const committed = { text: "everything committed" } as const;
const pushed = { text: "everything pushed" } as const;
const unpushed = { text: "1 commit not pushed", waits: true } as const;
const empty = "Everything is committed. Changes in your folder show here.";

const states: Record<Step, State> = {
  open: { facts: [{ text: "3 files not committed", waits: true }, pushed] },
  out: { facts: [committed, pushed], empty: "BIL-52 is out of your folder. Its work is kept." },
  committed: {
    facts: [committed, unpushed],
    next: { word: "Merge into develop", sure: "Merge it now", leadsTo: "merged" },
    empty,
    back: { text: `Last commit: ${title}. It is not pushed.`, word: "Undo the commit", leadsTo: "open" },
  },
  merged: {
    facts: [committed, unpushed],
    next: { word: "Push develop", sure: "Push develop now", leadsTo: "pushed" },
    empty,
    back: {
      text: "Last merge: feat/currency into develop. It is not pushed.",
      word: "Undo the merge",
      leadsTo: "committed",
    },
  },
  pushed: {
    facts: [committed, pushed],
    empty: "develop is pushed. Nothing to do in git.",
    back: { text: "", word: "Start the example again", leadsTo: "open" },
  },
};

/** Finished work in the user's folder: commit it, merge it, push it, and go back. */
export function startGit(): void {
  const example = find("[data-git]");
  const parts =
    example &&
    findParts(example, {
      landed: "[data-landed]",
      place: "[data-landed-place]",
      out: "[data-take-out]",
      facts: "[data-git-facts]",
      next: "[data-git-next]",
      form: "[data-commit-form]",
      commit: "[data-commit]",
      files: "[data-files]",
      diff: "[data-diff]",
      empty: "[data-git-empty]",
      back: "[data-git-back]",
      backText: "[data-git-back-text]",
      backButton: "[data-git-back-button]",
    });
  if (!parts) return;
  let step: Step = "open";
  let isSure = false;

  const focusOf = () => {
    if (states[step].next) return parts.next;
    if (step === "open") return parts.commit;
    return step === "out" ? parts.out : parts.empty;
  };
  const go = (to: Step) => {
    step = to;
    isSure = false;
    const { facts, next, empty: text, back } = states[to];
    const hasChanges = to === "open";
    const isOut = to === "out";
    parts.facts.replaceChildren(...facts.map((fact) => textElement("span", fact.waits ? "hum" : "mut", fact.text)));
    parts.next.hidden = !next;
    if (next) setWord(parts.next, next.word);
    for (const part of [parts.form, parts.files, parts.diff]) part.hidden = !hasChanges;
    parts.empty.hidden = hasChanges;
    parts.empty.textContent = text ?? "";
    parts.back.hidden = !back;
    if (back) {
      parts.backText.textContent = back.text;
      setWord(parts.backButton, back.word);
    }
    parts.landed.hidden = !hasChanges && !isOut;
    setWord(parts.out, isOut ? "Put it back in my folder" : "Take it out again");
    setStatus(parts.place, isOut ? "todo" : "done", isOut ? "Not in your folder" : "Done, in your folder");
    focusOf().focus({ preventScroll: true });
  };
  parts.commit.addEventListener("click", () => {
    go("committed");
  });
  parts.next.addEventListener("click", () => {
    const { next } = states[step];
    if (!next) return;
    if (isSure) go(next.leadsTo);
    else {
      isSure = true;
      setWord(parts.next, next.sure);
    }
  });
  parts.backButton.addEventListener("click", () => {
    const { back } = states[step];
    if (back) go(back.leadsTo);
  });
  parts.out.addEventListener("click", () => {
    go(step === "out" ? "open" : "out");
  });
}
