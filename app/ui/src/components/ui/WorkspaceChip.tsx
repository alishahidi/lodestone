import type { CSSProperties } from "react";
import { cn } from "@/lib/cn";

// Muted hues so the chips tell workspaces apart without competing with the accent.
const HUES = [215, 160, 275, 30, 190, 340, 95, 250];

function hueFor(key: string): number {
  let h = 0;
  for (const ch of key) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
  return HUES[h % HUES.length] ?? 215;
}

/** Coloured square with a workspace's initial. Decorative: the name is always next to it. */
export function WorkspaceChip({ id, name, className }: { id: string; name: string; className?: string }) {
  const hue = hueFor(id);
  return (
    <span
      aria-hidden
      className={cn(
        "grid size-5 shrink-0 place-items-center rounded-[5px] text-[0.6875rem] font-bold uppercase",
        "bg-[hsl(var(--chip-h)_45%_50%/0.16)] text-[hsl(var(--chip-h)_70%_72%)] shadow-[inset_0_0_0_1px_hsl(var(--chip-h)_50%_60%/0.28)]",
        "light:bg-[hsl(var(--chip-h)_60%_50%/0.12)] light:text-[hsl(var(--chip-h)_60%_32%)]",
        className,
      )}
      style={{ "--chip-h": hue } as CSSProperties}
    >
      {name.trim().charAt(0) || "?"}
    </span>
  );
}
