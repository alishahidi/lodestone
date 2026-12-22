import { useLayoutEffect, useRef } from "react";

/** For a part of a screen that goes away by itself: when it had the keyboard, that goes on from the start of the screen. */
export function useKeepFocus<T extends HTMLElement>() {
  const part = useRef<T>(null);
  useLayoutEffect(() => {
    const own = part.current;
    return () => {
      if (own?.contains(document.activeElement)) document.getElementById("main")?.focus();
    };
  }, []);
  return part;
}
