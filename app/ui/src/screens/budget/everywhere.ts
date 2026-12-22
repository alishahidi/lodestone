import { useWorkspaces } from "@/queries/hooks";

/** The daily limit is for the whole computer. With more than one workspace, its name has to say so. */
export function useEverywhere(): string {
  return (useWorkspaces().data?.length ?? 1) > 1 ? ", everywhere" : "";
}
