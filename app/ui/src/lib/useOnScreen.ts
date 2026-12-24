import { useEffect, type RefObject } from "react";

/** Calls `onSeen` once a good part of an element is on the screen while the window can be seen. */
export function useOnScreen(part: RefObject<Element | null>, onSeen: () => void) {
  useEffect(() => {
    if (!part.current) return;
    let isThere = false;
    const look = () => {
      if (isThere && document.visibilityState === "visible") onSeen();
    };
    const observer = new IntersectionObserver(
      (entries) => {
        isThere = entries.at(-1)?.isIntersecting ?? false;
        look();
      },
      { threshold: 0.3 },
    );
    observer.observe(part.current);
    document.addEventListener("visibilitychange", look);
    return () => {
      observer.disconnect();
      document.removeEventListener("visibilitychange", look);
    };
  }, [part, onSeen]);
}
