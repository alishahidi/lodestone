import { Component, useEffect, useLayoutEffect, useRef, type ReactNode, type RefObject } from "react";
import { fadeAway, moveFrom, placesOf, type Places } from "@/lib/motion";

interface Props {
  /** What the moving parts are in. Each of them has its id as `data-move`. */
  box: RefObject<HTMLElement | null>;
  /** The ids of the moving parts. */
  ids: string[];
  /** Changes when one of them comes, goes or gets another place. */
  order: string;
  children: ReactNode;
}

/**
 * Lets rows and cards slide to a new place, and come and go softly. Only a class can look at the screen right before React
 * changes it.
 */
export class Moves extends Component<Props> {
  override getSnapshotBeforeUpdate(before: Props): Places | null {
    return before.order === this.props.order ? null : placesOf(this.props.box.current, new Set(this.props.ids));
  }
  override componentDidUpdate(_props: Props, _state: unknown, places: Places | null) {
    if (places) moveFrom(this.props.box.current, places);
  }
  override render() {
    return this.props.children;
  }
}

/** Put it into something that opens over the screen: when that is taken away, it fades. */
export function Leaves({ of }: { of?: RefObject<HTMLElement | null> }) {
  const mark = useRef<HTMLSpanElement>(null);
  const isIn = useRef(false);
  useEffect(() => {
    isIn.current = true;
  }, []);
  useLayoutEffect(() => {
    const el = of?.current ?? mark.current?.parentElement ?? null;
    return () => {
      if (isIn.current) fadeAway(el);
    };
  }, [of]);
  return <span ref={mark} hidden />;
}
