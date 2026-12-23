import { useLayoutEffect, useRef } from "react";

/**
 * Scrolls a box so that what is chosen in it can be seen, and only the box: the screen around it stays. `where` changes
 * when another one is chosen or when it moves. The chosen one has the attribute `aria-pressed="true"`.
 */
export function useInSight<T extends HTMLElement>(where: string) {
  const box = useRef<T>(null);
  useLayoutEffect(() => {
    const chosen = box.current?.querySelector('[aria-pressed="true"]');
    if (!box.current || !chosen) return;
    const [outer, inner] = [box.current.getBoundingClientRect(), chosen.getBoundingClientRect()];
    if (inner.top < outer.top || inner.bottom > outer.bottom) {
      box.current.scrollTop += inner.top + inner.height / 2 - (outer.top + outer.height / 2);
    }
    if (inner.left < outer.left || inner.right > outer.right) {
      box.current.scrollLeft += inner.left + inner.width / 2 - (outer.left + outer.width / 2);
    }
  }, [where]);
  return box;
}
