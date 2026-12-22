import { useEffect, useRef, useState } from "react";
import { logoFrame, WORD_WIDTH } from "./logoFrame";

const OPENING_MS = 760;

/** Moves a value between 0 and 1 over time, from wherever it is now, so it can turn back half way. */
function useProgress(goal: 0 | 1): number {
  const [progress, setProgress] = useState<number>(goal);
  const current = useRef<number>(goal);
  useEffect(() => {
    const from = current.current;
    if (from === goal) return;
    const still = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    const duration = still ? 0 : OPENING_MS * Math.abs(goal - from);
    const start = performance.now();
    let request = 0;
    const step = (now: number) => {
      const done = duration === 0 ? 1 : Math.max(0, Math.min(1, (now - start) / duration));
      current.current = from + (goal - from) * done;
      setProgress(current.current);
      if (done < 1) request = requestAnimationFrame(step);
    };
    request = requestAnimationFrame(step);
    return () => cancelAnimationFrame(request);
  }, [goal]);
  return progress;
}

/** The Lodestone logo. Changing `extended` animates it between the magnet and the word. */
export function Logo({ extended = true, height = 20 }: { extended?: boolean; height?: number }) {
  const frame = logoFrame(useProgress(extended ? 1 : 0), height <= 24);
  return (
    <svg
      role="img"
      aria-label="Lodestone"
      className="block flex-none overflow-visible"
      viewBox={`0 4 ${WORD_WIDTH} 32`}
      width={Math.round((WORD_WIDTH * height) / 32)}
      height={height}
    >
      {frame.letters.map((letter, i) => (
        <path
          key={i}
          d={letter.path}
          transform={`translate(${letter.x} 0)`}
          opacity={letter.opacity}
          fill="none"
          stroke="var(--fg)"
          strokeWidth={5}
        />
      ))}
      <path d={frame.arch} fill="var(--fg)" />
      <path d={frame.legs} fill="var(--fg)" />
      <path d={frame.stone} fill="var(--acc)" />
    </svg>
  );
}
