import { clearMocks } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { commands } from "@/bindings";
import { installMockIpc } from "./ipc";

describe("mock IPC", () => {
  beforeEach(() => installMockIpc());
  afterEach(() => clearMocks());

  it("serves seeded workspaces and project summaries", async () => {
    const workspaces = await commands.workspaceList();
    expect(workspaces.map((w) => w.name)).toEqual(["Client work", "Personal"]);
    const personal = workspaces.find((w) => w.name === "Personal");
    const projects = await commands.projectList(personal?.id ?? "");
    expect(projects.length).toBeGreaterThan(0);
    expect(projects[0]?.weighted_tokens).toBeGreaterThanOrEqual(0);
  });

  it("creates a workspace and a project, and refuses a reused folder", async () => {
    const ws = await commands.workspaceCreate("Lab", "");
    const input = { workspace_id: ws.id, name: "", root_path: "/tmp/lab", stack_hint: "" };
    const p = await commands.projectCreate(input);
    expect(p.name).toBe("lab");
    expect(p.status).toBe("draft");
    await expect(commands.projectCreate(input)).rejects.toMatchObject({ code: "conflict" });
  });

  it("returns structured errors for missing records", async () => {
    await expect(commands.workspaceGet("nope")).rejects.toMatchObject({ code: "not_found" });
  });
});
