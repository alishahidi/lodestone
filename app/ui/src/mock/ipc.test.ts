import { clearMocks } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { commands, events } from "@/bindings";
import { installMockIpc } from "./ipc";

describe("mock IPC", () => {
  beforeEach(() => installMockIpc());
  afterEach(() => clearMocks());

  it("serves seeded workspaces and project summaries", async () => {
    const workspaces = await commands.workspaceList();
    expect(workspaces.map((w) => w.name)).toEqual(["Acme Platform", "Client sandbox", "Side projects"]);
    const projects = await commands.projectList(workspaces[0]?.id ?? "");
    expect(projects.map((p) => p.project.name)).toContain("billing-api");
    expect(projects[0]?.weighted_tokens).toBe(4_820_000);
  });

  it("creates a workspace and a project, and refuses a reused folder", async () => {
    const ws = await commands.workspaceCreate("Lab", "");
    const input = { workspace_id: ws.id, name: "", root_path: "/tmp/lab", stack_hint: "" };
    const p = await commands.projectCreate(input);
    expect(p.name).toBe("lab");
    expect(p.status).toBe("draft");
    await expect(commands.projectCreate(input)).rejects.toMatchObject({ code: "conflict" });
  });

  it("streams the tiny test run", async () => {
    const seen: string[] = [];
    const stop = await events.runOutput.listen((e) => seen.push(e.payload.run_id));
    const result = await commands.debugHelloRun("t1");
    stop();
    expect(result.outcome.exit_status).toBe("success");
    expect(new Set(seen)).toEqual(new Set(["t1"]));
  });

  it("returns structured errors for missing records", async () => {
    await expect(commands.workspaceGet("nope")).rejects.toMatchObject({ code: "not_found" });
  });
});
