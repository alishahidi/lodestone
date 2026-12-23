import { useEffect, useRef } from "react";

/** Whether the component is still there, for what comes back later. What failed is said in a toast when it is not. */
export function useIsHere() {
  const isHere = useRef(true);
  useEffect(() => {
    isHere.current = true;
    return () => {
      isHere.current = false;
    };
  }, []);
  return isHere;
}
