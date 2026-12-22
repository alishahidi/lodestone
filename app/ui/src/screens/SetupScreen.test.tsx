import { screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { HealthReport } from "@/bindings";
import { renderWithProviders } from "@/test/render";
import { claudeInstallSteps, SetupScreen } from "./SetupScreen";

const missing: HealthReport = {
  claude: { found: false, path: null, version: null, problem: "Claude Code was not found on this computer." },
  claude_auth: null,
  git: { found: true, path: "/usr/bin/git", version: "2.53.0", problem: null },
  claude_override: null,
  ready: false,
  os: "linux",
};

const mocks = vi.hoisted(() => ({ healthCheck: vi.fn(), settingsSetClaudePath: vi.fn() }));
vi.mock("@/bindings", () => ({ commands: mocks }));

describe("SetupScreen", () => {
  it("shows install steps when claude is missing", async () => {
    mocks.healthCheck.mockResolvedValue(missing);
    renderWithProviders(<SetupScreen />);
    expect(await screen.findByText("Claude Code was not found on this computer.")).toBeInTheDocument();
    expect(screen.getByText(/claude.ai\/install.sh/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Check again/ })).toBeInTheDocument();
    expect(screen.queryByText("Everything is ready.")).not.toBeInTheDocument();
  });

  it("gives Windows its own steps", () => {
    expect(claudeInstallSteps("windows")[0]).toContain("install.ps1");
  });
});
