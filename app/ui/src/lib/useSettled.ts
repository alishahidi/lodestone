import { useEffect, useState } from "react";

/** How long the buttons do nothing after something appears: a click that was meant for what was there before must not count. */
const SETTLE = 600;

/** Whether what just appeared was there long enough to be clicked on purpose. */
export function useSettled(): boolean {
  const [settled, setSettled] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setSettled(true), SETTLE);
    return () => clearTimeout(timer);
  }, []);
  return settled;
}
