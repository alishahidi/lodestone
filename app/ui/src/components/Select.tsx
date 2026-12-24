import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState, type CSSProperties, type KeyboardEvent } from "react";
import { cn } from "@/lib/cn";
import { Icon, type IconName } from "./Icon";
import { Leaves } from "./Moves";

/** One entry of a {@link Select}. */
export interface Option<T extends string = string> {
  value: T;
  label: string;
  /** A short word at its end, for example "shared". */
  note?: string;
}

/** From so many entries on, there is a box to find one. */
const MANY = 12;
/** Letters that follow each other so fast belong to one word. */
const PAUSE = 600;
/** Room between the control and its list, and between the list and the edge of the window. */
const [GAP, EDGE] = [4, 8];
const MOST_HEIGHT = 340;

/** Where the list goes: below the control, or above it when there is more room. Never out of the window. */
function placeOf(control: HTMLElement, list: HTMLElement): CSSProperties {
  const at = control.getBoundingClientRect();
  const below = innerHeight - at.bottom - GAP - EDGE;
  const above = at.top - GAP - EDGE;
  const isBelow = below >= Math.min(list.scrollHeight, MOST_HEIGHT) || below >= above;
  const width = Math.max(list.offsetWidth, at.width);
  return {
    minWidth: at.width,
    left: Math.max(EDGE, Math.min(at.left, innerWidth - EDGE - width)),
    maxHeight: Math.min(MOST_HEIGHT, Math.max(isBelow ? below : above, 96)),
    ...(isBelow ? { top: at.bottom + GAP } : { bottom: innerHeight - at.top + GAP }),
  };
}

/**
 * Chooses one of a list. Arrow keys, Home and End move, letters jump, Enter takes, Esc closes. The list stands beside the
 * control in the page, so it also works inside a dialog, which keeps the keyboard to itself.
 */
export function Select<T extends string>({ value, options, onChange, find, placeholder = "Choose", icon, disabled, busy, look = "field", className, id, ...said }: {
  value: T | "";
  options: Option<T>[];
  onChange: (value: T) => void;
  /** What the box says that finds an entry, for example "Find a branch". Long lists have one always. */
  find?: string;
  /** What stands there while nothing is chosen. */
  placeholder?: string;
  icon?: IconName;
  disabled?: boolean;
  /** The choice is being saved. */
  busy?: boolean;
  /** `plain` has no edge until it is used, for inside of another box. */
  look?: "field" | "plain";
  className?: string;
  id?: string;
  title?: string;
  "aria-label"?: string;
  "aria-describedby"?: string;
  "aria-invalid"?: boolean;
}) {
  const own = useId();
  const listId = `${own}-list`;
  const control = useRef<HTMLButtonElement>(null);
  const pop = useRef<HTMLDivElement>(null);
  const [isOpen, setOpen] = useState(false);
  const [words, setWords] = useState("");
  const [at, setAt] = useState(0);
  const [place, setPlace] = useState<CSSProperties>({});
  const typed = useRef({ word: "", when: 0 });
  const finds = find ?? (options.length > MANY ? "Find" : undefined);
  const wanted = words.trim().toLowerCase();
  const shown = wanted ? options.filter((o) => o.label.toLowerCase().includes(wanted)) : options;
  const chosen = options.find((o) => o.value === value);
  const active = isOpen ? shown[at] : undefined;
  const idOf = (i: number) => `${own}-${i}`;

  const open = (index = Math.max(0, options.findIndex((o) => o.value === value))) => {
    if (disabled || busy || isOpen) return;
    setWords("");
    setAt(index);
    setOpen(true);
  };
  const close = useCallback((keepsFocus = true) => {
    setOpen(false);
    if (keepsFocus) control.current?.focus();
  }, []);
  const take = (option: Option<T> | undefined) => {
    if (!option) return;
    close();
    if (option.value !== value) onChange(option.value);
  };

  useLayoutEffect(() => {
    if (!isOpen) return;
    const put = () => control.current && pop.current && setPlace(placeOf(control.current, pop.current));
    put();
    // The list follows when what is around it scrolls.
    const onScroll = (e: Event) => !pop.current?.contains(e.target as Node) && put();
    window.addEventListener("resize", put);
    window.addEventListener("scroll", onScroll, true);
    return () => {
      window.removeEventListener("resize", put);
      window.removeEventListener("scroll", onScroll, true);
    };
  }, [isOpen]);
  useEffect(() => {
    if (!isOpen) return;
    pop.current?.querySelector("input")?.focus();
    const onDown = (e: PointerEvent) => {
      const to = e.target as Node;
      if (!pop.current?.contains(to) && !control.current?.contains(to)) close(false);
    };
    document.addEventListener("pointerdown", onDown, true);
    return () => document.removeEventListener("pointerdown", onDown, true);
  }, [isOpen, close]);
  useEffect(() => {
    if (isOpen) pop.current?.querySelector(`[data-at="${at}"]`)?.scrollIntoView?.({ block: "nearest" });
  }, [isOpen, at, words]);

  /** Goes to the next entry that begins with what is typed. The same letter again goes on to the one after it. */
  const jump = (letter: string) => {
    const now = performance.now();
    const isGoingOn = now - typed.current.when < PAUSE;
    const word = isGoingOn ? typed.current.word + letter : letter;
    typed.current = { word, when: now };
    const isRepeated = [...word].every((l) => l === word[0]);
    const start = isRepeated ? word[0]! : word;
    const from = Math.max(0, isOpen ? at : options.findIndex((o) => o.value === value));
    const order = options.map((_, i) => (from + i + (isRepeated ? 1 : 0)) % options.length);
    const found = order.find((i) => options[i]!.label.toLowerCase().startsWith(start));
    if (found === undefined) return open();
    if (isOpen) setAt(found);
    else open(found);
  };

  const keys = (e: KeyboardEvent) => {
    if (e.nativeEvent.isComposing || e.ctrlKey || e.metaKey) return;
    const last = shown.length - 1;
    const isFinding = e.target instanceof HTMLInputElement;
    if (!isOpen) {
      if (["ArrowDown", "ArrowUp", "Enter", " "].includes(e.key)) open();
      else if (e.key === "Home") open(0);
      else if (e.key === "End") open(options.length - 1);
      else if (e.key.length === 1 && !e.altKey) jump(e.key.toLowerCase());
      else return;
    } else if (e.key === "ArrowDown") setAt(Math.min(last, at + 1));
    else if (e.key === "ArrowUp") setAt(Math.max(0, at - 1));
    else if (e.key === "PageDown") setAt(Math.min(last, at + 8));
    else if (e.key === "PageUp") setAt(Math.max(0, at - 8));
    // In the box that finds, they belong to its words once there are some.
    else if (e.key === "Home" && !words) setAt(0);
    else if (e.key === "End" && !words) setAt(last);
    else if (e.key === "Enter" || (e.key === " " && !isFinding)) take(shown[at]);
    else if (e.key === "Escape") close();
    else if (e.key === "Tab") return close();
    else if (e.key.length === 1 && !isFinding) jump(e.key.toLowerCase());
    else return;
    e.preventDefault();
    e.stopPropagation();
  };

  const spoken = { "aria-expanded": isOpen, "aria-controls": listId, "aria-haspopup": "listbox" } as const;
  return (
    <>
      <button
        ref={control}
        id={id}
        type="button"
        role="combobox"
        {...said}
        {...spoken}
        aria-activedescendant={active && !finds ? idOf(at) : undefined}
        aria-busy={busy || undefined}
        disabled={disabled}
        className={cn("sel", look === "plain" && "plain", className)}
        onClick={() => (isOpen ? close() : open())}
        onKeyDown={keys}
      >
        {icon && <Icon name={icon} />}
        <span dir="auto" className={cn("min-w-0 flex-1 truncate", !chosen && "text-fg3")}>
          {chosen?.label ?? placeholder}
        </span>
        {busy ? <span className="spin" aria-hidden /> : <Icon name="chevd" className="turn text-fg3" />}
      </button>
      {isOpen && (
        <div ref={pop} className="pop" style={place} onKeyDown={keys}>
          <Leaves of={pop} />
          {finds && (
            <div className="find">
              <Icon name="search" />
              <input
                role="combobox"
                {...spoken}
                aria-autocomplete="list"
                aria-label={finds}
                aria-activedescendant={active && idOf(at)}
                placeholder={finds}
                spellCheck={false}
                autoComplete="off"
                value={words}
                onChange={(e) => {
                  setWords(e.target.value);
                  setAt(0);
                }}
              />
            </div>
          )}
          {shown.length === 0 && (
            <p role="status" className="px-3 py-2 text-fg2">
              Nothing has “{words.trim()}” in its name.
            </p>
          )}
          <ul id={listId} role="listbox" aria-label={said["aria-label"] ?? "Choices"} className="scroll min-h-0 p-1">
            {shown.map((o, i) => (
              <li
                key={o.value}
                id={idOf(i)}
                data-at={i}
                role="option"
                aria-selected={o.value === value}
                className={cn("opt", i === at && "at")}
                onPointerMove={() => i !== at && setAt(i)}
                // The focus stays where it is.
                onPointerDown={(e) => e.preventDefault()}
                onClick={() => take(o)}
              >
                <Icon name="check" className={o.value === value ? "text-accent" : "invisible"} />
                <span dir="auto" className="min-w-0 flex-1 wrap-anywhere">
                  {o.label}
                </span>
                {o.note && <span className="shrink-0 text-xs text-fg2">{o.note}</span>}
              </li>
            ))}
          </ul>
        </div>
      )}
    </>
  );
}

/** Entries that are called what they are. */
export const named = (names: string[]): Option[] => names.map((n) => ({ value: n, label: n }));

/** Entries from a list of words, in their order. */
export const worded = <T extends string>(words: Record<T, string>): Option<T>[] => (Object.entries(words) as [T, string][]).map(([value, label]) => ({ value, label }));
