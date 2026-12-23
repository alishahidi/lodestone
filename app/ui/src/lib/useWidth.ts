import { useEffect, useRef, useState, type RefObject } from "react";

/** How wide an element is, in pixels. Zero until it is measured. */
export function useWidth<T extends HTMLElement>(): [RefObject<T | null>, number] {
  const box = useRef<T>(null);
  const [width, setWidth] = useState(0);
  useEffect(() => {
    if (!box.current) return;
    const look = new ResizeObserver(([entry]) => entry && setWidth(entry.contentRect.width));
    look.observe(box.current);
    return () => look.disconnect();
  }, []);
  return [box, width];
}
