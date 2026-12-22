import { useState, type ReactNode } from "react";
import type { Project } from "@/bindings";
import { TrustDialog } from "./TrustDialog";

/** Runs something of the project only once the user trusts it. Show `dialog` next to the button. */
export function useTrustFirst(project: Project): { withTrust: (run: () => void) => void; dialog: ReactNode } {
  const [waiting, setWaiting] = useState<(() => void) | null>(null);
  return {
    withTrust: (run) => (project.trusted_at ? run() : setWaiting(() => run)),
    dialog: waiting && (
      <TrustDialog
        project={project}
        onClose={() => setWaiting(null)}
        onTrusted={() => {
          setWaiting(null);
          waiting();
        }}
      />
    ),
  };
}
