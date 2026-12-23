import { useState, type ReactNode } from "react";
import type { Project } from "@/bindings";
import { TrustDialog } from "./TrustDialog";

interface TrustFirst {
  withTrust: (run: () => void) => void;
  dialog: ReactNode;
}

/** Runs something of these projects only once the user trusts all of them. Asks for one after the other. Show `dialog` next to the button. */
export function useTrustAll(projects: Project[]): TrustFirst {
  const [waiting, setWaiting] = useState<(() => void) | null>(null);
  // The projects on the screen can be older than the last answer.
  const [trusted, setTrusted] = useState<string[]>([]);
  const strangers = (known: string[]) => projects.filter((p) => !p.trusted_at && !known.includes(p.id));
  const [asked, ...later] = strangers(trusted);
  return {
    withTrust: (run) => (asked ? setWaiting(() => run) : run()),
    dialog: waiting && asked && (
      <TrustDialog
        key={asked.id}
        project={asked}
        more={later.length > 0}
        onClose={() => setWaiting(null)}
        onTrusted={() => {
          setTrusted([...trusted, asked.id]);
          if (later.length > 0) return;
          setWaiting(null);
          waiting();
        }}
      />
    ),
  };
}

/** The same for one project. */
export const useTrustFirst = (project: Project): TrustFirst => useTrustAll([project]);
