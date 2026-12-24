import { getCurrentWebview } from "@tauri-apps/api/webview";
import { readStored, writeStored } from "./storage";

/** How much larger everything is drawn. */
export type TextScale = "0.9" | "1" | "1.15" | "1.3";

const KEY = "lodestone.textScale";
const all: readonly string[] = ["0.9", "1", "1.15", "1.3"];

/** The size that the user chose on this computer. */
export function readTextScale(): TextScale {
  const kept = readStored(KEY) ?? "1";
  return all.includes(kept) ? (kept as TextScale) : "1";
}

/** Draws the whole window in this size, and remembers it. */
export async function setTextScale(size: TextScale): Promise<void> {
  await getCurrentWebview().setZoom(Number(size));
  writeStored(KEY, size);
}

/** Draws the window as the user chose it the last time. */
export async function keepTextScale(): Promise<void> {
  const size = readTextScale();
  if (size !== "1") await setTextScale(size).catch(() => undefined);
}
