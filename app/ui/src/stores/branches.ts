import { create } from "zustand";
import { createJSONStorage, persist } from "zustand/middleware";
import type { BranchChoice } from "@/bindings";
import { readStored, writeStored } from "@/lib/storage";

/** One branch for several projects. A new one without a name gets the one that Lodestone suggests. */
export interface BranchForAll {
  isNew: boolean;
  name?: string;
}

interface Branches {
  /** What the user chose for a workspace task, by its id. Nothing means what is checked out. */
  forAll: Record<string, BranchForAll | undefined>;
  chooseForAll: (changeId: string, choice: BranchForAll | undefined) => void;
  /** What the user chose for the next work of a project, instead of what Lodestone would do. */
  chosen: Record<string, BranchChoice | undefined>;
  /** The projects whose new name the user wrote. Another name follows the request. */
  named: Record<string, boolean>;
  choose: (projectId: string, choice: BranchChoice | undefined, isNamed?: boolean) => void;
}

/** The branch for the next work. The request and the plan that is made of it share it. It is kept like the words of the request. */
export const useBranches = create<Branches>()(persist((set) => ({
  forAll: {},
  chooseForAll: (id, choice) => set((s) => ({ forAll: { ...s.forAll, [id]: choice } })),
  chosen: {},
  named: {},
  choose: (projectId, choice, isNamed = false) =>
    set((s) => ({ chosen: { ...s.chosen, [projectId]: choice }, named: { ...s.named, [projectId]: isNamed } })),
}), { name: "lodestone.branches", storage: createJSONStorage(() => ({ getItem: readStored, setItem: writeStored, removeItem: () => {} })) }));
