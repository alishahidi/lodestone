import { Fragment, useState, type KeyboardEvent, type ReactNode } from "react";
import type { CodePart } from "@/bindings";
import { Button } from "@/components/Button";
import { cn } from "@/lib/cn";
import { pieces } from "@/lib/codeColors";
import { plural } from "@/lib/format";
import { withGaps, type Line, type Shown } from "@/lib/patch";

/** So many rows are drawn without asking. */
const MOST = 3000;

const colours = { word: "cw", text: "ct", note: "cn", number: "cm" };

function Code({ line }: { line: Line }) {
  return <>{pieces(line.text).map(({ text, sort }, i) => (sort ? <span key={i} className={colours[sort]}>{text}</span> : text))}</>;
}

/** Two lines that stand beside each other, or one under the other. */
interface Pair {
  left: Line | null;
  right: Line | null;
}

/** What was removed stands beside what came for it. */
function pairsOf(lines: Line[]): Pair[] {
  const pairs: Pair[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i]!;
    if (line.sign === " ") {
      pairs.push({ left: line, right: line });
      i += 1;
      continue;
    }
    const run = lines.slice(i).findIndex((l) => l.part !== line.part);
    const all = run < 0 ? lines.slice(i) : lines.slice(i, i + run);
    const gone = all.filter((l) => l.sign === "-");
    const came = all.filter((l) => l.sign === "+");
    for (let k = 0; k < Math.max(gone.length, came.length); k += 1) pairs.push({ left: gone[k] ?? null, right: came[k] ?? null });
    i += all.length;
  }
  return pairs;
}

type Row = { gap: { old: number; now: number; count: number } } | Pair;

function rowsOf(shown: Shown[], isTogether: boolean): Row[] {
  const rows: Row[] = [];
  let lines: Line[] = [];
  const put = () => {
    rows.push(...(isTogether ? lines.map((l): Pair => ({ left: l.sign === "+" ? null : l, right: l.sign === "-" ? null : l })) : pairsOf(lines)));
    lines = [];
  };
  for (const one of shown) {
    if ("line" in one) lines.push(one.line);
    else {
      put();
      rows.push(one);
    }
  }
  put();
  return rows;
}

const signs = { "+": "ad", "-": "de", " ": "" };

/** One file with its change: old and new beside each other or under each other. A number is a button: it asks about the line, or keeps a note. */
export function FileView({ path, lines, parts, text, isTogether, chosen, onChoose, under, notedLines, onTakeOut, cannotTakeOut }: {
  path: string;
  lines: Line[];
  parts: CodePart[];
  /** Every line as it is now, when it can be read. */
  text: string[] | null;
  isTogether: boolean;
  chosen: { from: number; to: number } | null;
  onChoose: (from: number, to: number) => void;
  /** What stands under a line: notes, and what the user asks there. */
  under: (line: number) => ReactNode;
  /** Lines with something under them are never left out. */
  notedLines: number[];
  onTakeOut?: (part: CodePart) => void;
  /** Why no part can be taken out now. */
  cannotTakeOut?: string;
}) {
  const [opened, setOpened] = useState<number[]>([]);
  const [isWhole, setWhole] = useState(false);
  const isOpen = (from: number, count: number) => opened.includes(from) || lines.length === 0 || count <= 3 || notedLines.some((n) => n >= from && n < from + count);
  const rows = rowsOf(withGaps(lines, text, isOpen), isTogether);
  const shown = isWhole ? rows : rows.slice(0, MOST);
  // The arrows walk over the numbers, so that a long file is one stop for the Tab key.
  const walk = (e: KeyboardEvent<HTMLDivElement>) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    const at = (e.target as HTMLElement).closest<HTMLElement>("[data-line]");
    if (!step || !at) return;
    const all = [...e.currentTarget.querySelectorAll<HTMLElement>("[data-line]")];
    const next = all[all.indexOf(at) + step];
    if (!next) return;
    e.preventDefault();
    next.focus();
  };
  const first = shown.find((r): r is Pair => "right" in r && r.right?.now != null)?.right?.now;
  const stop = chosen?.to ?? first;
  const number = (line: Line | null) =>
    line?.now != null ? (
      <button
        type="button"
        className="no"
        data-line={line.now}
        tabIndex={line.now === stop ? 0 : -1}
        aria-label={`Line ${line.now}: ask or keep a note`}
        title="Ask about this line, or keep a note. With Shift: up to here"
        onClick={(e) => (e.shiftKey && chosen ? onChoose(Math.min(chosen.from, line.now!), Math.max(chosen.to, line.now!)) : onChoose(line.now!, line.now!))}
      >
        {line.now}
      </button>
    ) : (
      <span className="no" />
    );
  const seenParts = new Set<number>();
  /** The button of a part stands at its first row. */
  const takeOut = (part: number | null | undefined) => {
    if (part == null || seenParts.has(part)) return null;
    seenParts.add(part);
    const one = parts[part];
    if (!one || !onTakeOut) return null;
    return <Button className="takeout" disabled={cannotTakeOut !== undefined} title={cannotTakeOut ?? "These lines are again as they were committed. You can undo it."} onClick={() => onTakeOut(one)}>Take this part out</Button>;
  };
  const isChosen = (line: Line | null) => Boolean(chosen && line?.now != null && line.now >= chosen.from && line.now <= chosen.to);
  return (
    <div className={cn("codeview", isTogether && "one")} role="group" aria-label={`Lines of ${path}`} dir="ltr" onKeyDown={walk}>
      {shown.map((row, i) => {
        if ("gap" in row) {
          const { now, count } = row.gap;
          return text ? (
            <button key={`gap ${now}`} type="button" className="fold" onClick={() => setOpened([...opened, now])}>{`${plural(count, "line")} without a change. Show ${count === 1 ? "it" : "them"}`}</button>
          ) : (
            <p key={`gap ${now}`} className="fold">{`${plural(count, "line")} without a change`}</p>
          );
        }
        const { left, right } = row;
        const part = left?.part ?? right?.part;
        const button = takeOut(part);
        const line = right?.now;
        return (
          <Fragment key={`${left?.old ?? ""} ${right?.now ?? ""} ${i}`}>
            {isTogether ? (
              <div className={cn("codeline", signs[(right ?? left)!.sign], isChosen(right) && "picked")} data-part={button ? part : undefined}>
                <span className="no">{left?.old}</span>
                {number(right)}
                <span className="sg">{(right ?? left)!.sign}</span>
                <span className="tx"><Code line={(right ?? left)!} /></span>
                {button}
              </div>
            ) : (
              <div className="codeline two" data-part={button ? part : undefined}>
                <span className={cn("no", left && signs[left.sign], !left && "none")}>{left?.old}</span>
                <span className={cn("tx", left && signs[left.sign], !left && "none")}><span className="sg">{left?.sign}</span>{left && <Code line={left} />}</span>
                <span className={cn("contents", isChosen(right) && "picked")}>
                  <span className={cn("nr", right && signs[right.sign], !right && "none")}>{number(right)}</span>
                  <span className={cn("tx", right && signs[right.sign], !right && "none")}><span className="sg">{right?.sign}</span>{right && <Code line={right} />}</span>
                </span>
                {button}
              </div>
            )}
            {line != null && under(line)}
          </Fragment>
        );
      })}
      {shown.length < rows.length && <button type="button" className="fold" onClick={() => setWhole(true)}>{`${rows.length - shown.length} more lines. Show them`}</button>}
    </div>
  );
}
