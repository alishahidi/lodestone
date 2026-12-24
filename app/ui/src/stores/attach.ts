import type { AttachedTo } from "@/bindings";

/** The place of a request as one text, for keys. */
export const placeKey = ({ kind, id }: AttachedTo) => `${kind}-${id}`;
