import { useEffect, useState } from "react";

/** So long nothing is said about what waits: most of it is there before that, and a sign would only flash. */
const LATE = 150;
/** What waits right after something else waited goes on where that was, without a gap. */
const SAME = 100;

let lastShown = -Infinity;

/** Whether `waits` has been true for so long that the user should see it. */
export function useLate(waits = true): boolean {
  const [isLate, setLate] = useState(() => performance.now() - lastShown < SAME);
  useEffect(() => {
    if (!waits) return;
    const timer = setTimeout(() => setLate(true), LATE);
    return () => {
      clearTimeout(timer);
      setLate(false);
    };
  }, [waits]);
  const shows = waits && isLate;
  useEffect(() => {
    if (!shows) return;
    return () => {
      lastShown = performance.now();
    };
  }, [shows]);
  return shows;
}
