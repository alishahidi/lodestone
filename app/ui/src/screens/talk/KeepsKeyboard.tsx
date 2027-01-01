import { Component, type ReactNode, type RefObject } from "react";

interface Props {
  /** The field that is shown now. Another one can take its place. */
  field: RefObject<HTMLTextAreaElement | null>;
  children: ReactNode;
}

/** The field that had the keyboard, and where the user wrote in it. */
interface Held {
  field: HTMLTextAreaElement;
  from: number;
  to: number;
  top: number;
}

/**
 * When one field takes the place of another one while the user writes, the new one goes on at the same place. It is a class because
 * only a class can look at the page right before React changes it: a moment later the keyboard is on nothing.
 */
export class KeepsKeyboard extends Component<Props> {
  getSnapshotBeforeUpdate(): Held | null {
    const field = this.props.field.current;
    if (!field || field !== document.activeElement) return null;
    return { field, from: field.selectionStart, to: field.selectionEnd, top: field.scrollTop };
  }

  componentDidUpdate(_props: Props, _state: unknown, held: Held | null) {
    const field = this.props.field.current;
    if (!held || !field || field === held.field || document.activeElement !== document.body) return;
    field.focus({ preventScroll: true });
    field.setSelectionRange(held.from, held.to);
    field.scrollTop = held.top;
  }

  render() {
    return this.props.children;
  }
}
