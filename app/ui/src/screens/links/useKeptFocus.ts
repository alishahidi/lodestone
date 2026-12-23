import { useEffect, useRef } from "react";

/** The id of the list of links that were found. */
export const FOUND_LIST = "found-links";

/**
 * Finds a place for the keyboard when what had it is gone: the next link that was found, or the start of the screen.
 * It belongs to the part of the screen that stays. The lists are read one after the other, so any part below can go.
 */
export function useKeptFocus() {
  const last = useRef<{ element: Element; wasFound: boolean } | null>(null);
  useEffect(() => {
    const follow = ({ target }: FocusEvent) => {
      if (target instanceof Element) last.current = { element: target, wasFound: target.closest(`#${FOUND_LIST}`) !== null };
    };
    document.addEventListener("focusin", follow);
    return () => document.removeEventListener("focusin", follow);
  }, []);
  // After every change of the screen: it costs nothing while the focus is somewhere.
  useEffect(() => {
    if (!last.current || last.current.element.isConnected || document.activeElement !== document.body) return;
    const next = last.current.wasFound ? document.querySelector<HTMLElement>(`#${FOUND_LIST} button`) : null;
    (next ?? document.getElementById("main"))?.focus();
  });
}
