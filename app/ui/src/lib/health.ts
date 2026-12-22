import type { HealthReport } from "@/bindings";

/** What the requirements check found, one answer per requirement. */
export interface ToolChecks {
  claude: boolean;
  /** Null while it cannot be known, because Claude Code is missing or did not answer. */
  signedIn: boolean | null;
  git: boolean;
}

/** Reduces a health report to one answer per requirement. */
export function toolChecks(report: HealthReport): ToolChecks {
  return {
    claude: report.claude.found && !report.claude.problem,
    signedIn: report.claude_auth?.logged_in ?? null,
    git: report.git.found && !report.git.problem,
  };
}
