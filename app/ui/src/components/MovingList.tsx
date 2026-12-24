import { useRef, type ReactNode } from "react";
import { Moves } from "./Moves";

/** A list whose rows come, go and change their places softly. Each row has its id as `data-move`. */
export function MovingList({ ids, label, children }: { ids: string[]; label?: string; children: ReactNode }) {
  const box = useRef<HTMLUListElement>(null);
  return (
    <Moves box={box} ids={ids} order={ids.join()}>
      <ul ref={box} aria-label={label}>
        {children}
      </ul>
    </Moves>
  );
}
