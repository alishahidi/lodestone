import { useEffect, useRef, useState } from "react";
import { tauriEvents } from "@/bindings";

/** What is dropped on the window while this is on the screen. Says whether something is held over it now. */
export function useDroppedPaths(onDrop: (paths: string[]) => void): boolean {
  const latest = useRef(onDrop);
  const [isOver, setIsOver] = useState(false);
  useEffect(() => {
    latest.current = onDrop;
  });
  useEffect(() => {
    const listening = [
      // A picture that is dragged out of a page has no path.
      tauriEvents.dragEnter.listen(({ payload }) => setIsOver(payload.paths.length > 0)),
      tauriEvents.dragLeave.listen(() => setIsOver(false)),
      tauriEvents.dragDrop.listen(({ payload }) => {
        setIsOver(false);
        if (payload.paths.length > 0) latest.current(payload.paths);
      }),
    ];
    // One that cannot be stopped is gone already, with what it listened to.
    return () => listening.forEach((one) => void one.then((stop) => stop()).catch(() => undefined));
  }, []);
  return isOver;
}
