import { useLayoutEffect, useRef, type RefObject } from "react";

/**
 * For a part of a screen whose controls go away when `state` changes: when one of them had the keyboard, the part itself
 * gets it. Returns what the part needs.
 */
export function useHoldFocus(part: RefObject<HTMLElement | null>, state: unknown) {
  const hadFocus = useRef(false);
  useLayoutEffect(() => {
    if (hadFocus.current && document.activeElement === document.body) part.current?.focus({ preventScroll: true });
  }, [part, state]);
  return {
    onFocus: () => void (hadFocus.current = true),
    // Without a next element, the one with the focus was taken away.
    onBlur: (e: { relatedTarget: EventTarget | null }) => void (hadFocus.current = e.relatedTarget === null),
  };
}
