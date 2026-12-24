import { create } from "zustand";
import type { BranchChoice } from "@/bindings";

interface Branches {
  /** What the user chose for the next work of a project, instead of what Lodestone would do. */
  chosen: Record<string, BranchChoice | undefined>;
  /** The projects whose new name the user wrote. Another name follows the request. */
  named: Record<string, boolean>;
  choose: (projectId: string, choice: BranchChoice | undefined, isNamed?: boolean) => void;
}

/** The branch for the next work. The request and the plan that is made of it share it. */
export const useBranches = create<Branches>()((set) => ({
  chosen: {},
  named: {},
  choose: (projectId, choice, isNamed = false) =>
    set((s) => ({ chosen: { ...s.chosen, [projectId]: choice }, named: { ...s.named, [projectId]: isNamed } })),
}));
