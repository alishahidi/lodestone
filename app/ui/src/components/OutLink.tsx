import type { ReactNode } from "react";
import { openLink } from "@/queries/links";

/** A link to a web page. It opens in the user's browser, never in this window. */
export function OutLink({ href, children }: { href: string; children: ReactNode }) {
  return (
    <a
      href={href}
      className="lk wrap-anywhere"
      onClick={(e) => {
        e.preventDefault();
        void openLink(href);
      }}
    >
      {children}
    </a>
  );
}
