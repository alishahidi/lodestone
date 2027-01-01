import { clearMocks } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { commands, events, type LinkDraft } from "@/bindings";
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
    const other = (await commands.workspaceList())[0]?.id ?? "";
    for (const again of [input, { ...input, root_path: "/tmp/lab/" }, { ...input, workspace_id: other }]) {
      await expect(commands.projectCreate(again)).rejects.toMatchObject({ code: "invalid" });
    }
  });

  it("refuses names, folders and claude paths the backend refuses", async () => {
    const invalid = { code: "invalid" };
    const project = { workspace_id: "ws0001", name: "", root_path: "/tmp/x", stack_hint: "" };
    await expect(commands.workspaceCreate("  ", "")).rejects.toMatchObject(invalid);
    await expect(commands.workspaceCreate("a".repeat(121), "")).rejects.toMatchObject(invalid);
    expect((await commands.workspaceCreate(` ${"a".repeat(120)} `, "")).name).toHaveLength(120);
    await expect(commands.workspaceUpdate("ws0001", "a".repeat(121), "")).rejects.toMatchObject(invalid);
    await expect(commands.projectCreate({ ...project, name: "a".repeat(121) })).rejects.toMatchObject(invalid);
    await expect(commands.projectCreate({ ...project, root_path: "tmp/x" })).rejects.toMatchObject(invalid);
    await expect(commands.settingsSetClaudePath("bin/claude")).rejects.toMatchObject(invalid);
    await expect(commands.settingsSetClaudePath("/not/there")).rejects.toMatchObject(invalid);
  });

  it("gives and checks task prefixes like the backend", async () => {
    const add = (name: string) =>
      commands.projectCreate({ workspace_id: "ws0001", name, root_path: `/tmp/${name}`, stack_hint: "" });
    const p = await add("billing-web");
    expect([p.key_prefix, (await add("42")).key_prefix]).toEqual(["BIL2", "TASK"]);
    const edit = (prefix: string) => commands.projectUpdate(p.id, p.name, "", prefix);
    for (const bad of ["", "A", "ABCDEFGHI", "2PAY", "PA-Y", "bil"]) {
      await expect(edit(bad)).rejects.toMatchObject({ code: "invalid" });
    }
    expect((await edit(" pay ")).key_prefix).toBe("PAY");
  });

  it("sizes a request, keeps it, and announces the try", async () => {
    const tries: number[] = [];
    await events.planProgress.listen(({ payload }) => tries.push(payload.attempt));
    const id = (await commands.projectList("ws0001"))[0]?.project.id ?? "";
    expect(await commands.planGet(id)).toBeNull();
    await expect(commands.planSizeRequest(id, "  ")).rejects.toMatchObject({ code: "invalid" });
    await expect(commands.planSetSize(id, "small")).rejects.toMatchObject({ code: "not_found" });
    const sized = await commands.planSizeRequest(id, " Dark theme ");
    expect([sized.request, sized.size, tries]).toEqual(["Dark theme", sized.answer.size, [1]]);
    await commands.planSetSize(id, "small");
    expect(await commands.planGet(id)).toMatchObject({ size: "small", answer: sized.answer });
  });

  it("turns an approved plan into tasks, once", async () => {
    const id = (await commands.projectList("ws0001"))[0]?.project.id ?? "";
    await commands.planSizeRequest(id, "Dark theme");
    await commands.planSetSize(id, "medium");
    await expect(commands.planApprove(id, 1, null)).rejects.toMatchObject({ code: "invalid" });
    await commands.planWriteRoadmap(id);
    const { roadmap_version } = await commands.planDocuments(id);
    await expect(commands.planApprove(id, 0, null)).rejects.toMatchObject({ code: "changed" });
    await commands.planApprove(id, roadmap_version ?? 0, null);
    const tasks = (await commands.planApproved(id)).flatMap((m) => m.tasks);
    expect(tasks.map((t) => t.key).slice(0, 2)).toEqual(["BIL-49", "BIL-50"]);
    expect((await commands.projectList("ws0001"))[0]?.tasks_total).toBe(48 + tasks.length);
    await expect(commands.planApprove(id, roadmap_version ?? 0, null)).rejects.toMatchObject({ code: "invalid" });
    await expect(commands.planSetSize(id, "large")).rejects.toMatchObject({ code: "invalid" });
  });

  it("works through an approved plan, and can be stopped", async () => {
    const id = (await commands.projectList("ws0001"))[0]?.project.id ?? "";
    await commands.planSizeRequest(id, "Dark theme");
    await commands.planSetSize(id, "small");
    await commands.projectTrust(id);
    await commands.projectPause(id);
    // One without any task cannot be started.
    await commands.projectTrust("pr0012");
    await expect(commands.projectStart("pr0012")).rejects.toMatchObject({ code: "invalid" });
    const steps: string[] = [];
    const end = await events.taskProgress.listen((e) => steps.push(e.payload.step));
    expect(await commands.planRunNow(id)).toMatchObject({ size: "small" });
    expect(await commands.projectStop(id)).toMatchObject({ status: "paused" });
    await vi.waitFor(async () => expect((await commands.planApproved(id))[0]?.tasks[0]?.status).toBe("ready"));
    await commands.projectStart(id);
    await vi.waitFor(async () => expect(await commands.projectGet(id)).toMatchObject({ status: "completed" }), 4000);
    end();
    expect(steps).toEqual(["preparing", "preparing", "working", "checking"]);
  }, 15_000);

  it("lists what ended while the app was open, when it ended and what comes next", async () => {
    window.history.replaceState(null, "", "?mock=quick");
    installMockIpc();
    window.history.replaceState(null, "", "/");
    const id = (await commands.projectList("ws0001"))[0]?.project.id ?? "";
    expect((await commands.workNow("ws0001")).ended).toEqual([]);
    await commands.projectStart(id);
    await vi.waitFor(async () => {
      const [first] = (await commands.workNow("ws0001")).ended;
      expect(first?.item.task).toMatchObject({ key: "BIL-1", status: "done" });
      expect(first?.next).toMatchObject({ kind: "task", key: "BIL-2", runs: true });
    });
    await commands.projectStop(id);
  });

  it("stops sizing when asked", async () => {
    const id = (await commands.projectList("ws0001"))[0]?.project.id ?? "";
    const sizing = commands.planSizeRequest(id, "Dark theme").catch((e: unknown) => e);
    await events.planProgress.once(() => void commands.planCancel(id));
    expect(await sizing).toMatchObject({ code: "cancelled" });
    expect(await commands.planGet(id)).toBeNull();
  });

  it("shows activity under today's task key", async () => {
    const billing = (await commands.projectList("ws0001"))[0]?.project;
    if (!billing) throw new Error("no seeded project");
    await commands.projectUpdate(billing.id, billing.name, "", "PAY");
    const keys = (await commands.activityList(billing.id, 20)).map((e) => e.task_key);
    expect(keys.filter(Boolean)).toEqual(["PAY-32", "PAY-31", "PAY-30"]);
  });

  it("keeps checkpoints of a task with work in its folder, and of no other", async () => {
    const kept = await commands.taskCheckpoints("task-32");
    expect(kept.map((c) => c.created_at)).toEqual(kept.map((c) => c.created_at).toSorted((a, b) => a - b));
    expect(kept[0]).toMatchObject({ kind: "start", attempt: 1, files: [] });
    for (const id of ["task-31", "task-34", "task-35"]) expect(await commands.taskCheckpoints(id)).toEqual([]);
    await expect(commands.taskCheckpoints("nope")).rejects.toMatchObject({ code: "not_found" });
  });

  const until = (id: string, state: object) => vi.waitFor(async () => expect(await commands.taskDetail(id)).toMatchObject(state), 4000);

  it("needs a moment to cancel a task", async () => {
    await commands.taskCancel("task-32", "Wrong file.");
    expect(await commands.taskDetail("task-32")).toMatchObject({ cancelling: true, task: { status: "in_progress" } });
    expect((await commands.workNow("ws0001")).running.find((i) => i.task.id === "task-32")).toMatchObject({ cancelling: true });
    await until("task-32", { cancelling: false, task: { status: "needs_human", status_reason: "You cancelled it: Wrong file." } });
  });

  it("refuses texts that are longer than the backend takes", async () => {
    // One character, but two for JavaScript.
    const [most, long] = ["\u{1F9ED}".repeat(4000), "x".repeat(4001)];
    const [first] = await commands.taskCheckpoints("task-32");
    await expect(commands.taskMessage("task-32", long)).rejects.toMatchObject({ code: "invalid" });
    await expect(commands.taskCancel("task-32", long)).rejects.toMatchObject({ code: "invalid" });
    await expect(commands.taskGoBack("task-32", first?.id ?? "", "retry", long)).rejects.toMatchObject({ code: "invalid" });
    expect(await commands.taskMessage("task-32", most)).toMatchObject({ text: most });
  });

  it("goes back to a checkpoint, and keeps what was there", async () => {
    const [first] = await commands.taskCheckpoints("task-32");
    const to = first?.id ?? "";
    expect(await commands.taskGoBack("task-32", to, "files", null)).toMatchObject({ status: "paused", status_reason: "Its files are back at a checkpoint." });
    const kept = await commands.taskCheckpoints("task-32");
    expect(kept.at(-1)).toMatchObject({ kind: "before" });
    // It waits for its turn first, like every task that is ready.
    expect(await commands.taskResume("task-32")).toMatchObject({ status: "ready" });
    await until("task-32", { task: { status: "in_progress" } });
    await expect(commands.taskGoBack("task-32", to, "retry", "  ")).rejects.toMatchObject({ code: "invalid" });
    await expect(commands.taskGoBack("task-32", "nope", "files", null)).rejects.toMatchObject({ code: "not_found" });
    const going = commands.taskGoBack("task-32", to, "retry", "Only the filter.");
    // Its session is ended first.
    await until("task-32", { task: { status: "needs_human" } });
    const again = await going;
    expect(again).toMatchObject({ status: "ready", attempts: 0, description: "Only the filter." });
    await expect(commands.taskGoBack("task-32", to, "files", null)).rejects.toMatchObject({ code: "invalid" });
    expect(await commands.taskCheckpoints("task-32")).toHaveLength(kept.length + 1);
    // The new session keeps its own, each with an id that no older one has.
    await until("task-32", { task: { status: "in_progress" } });
    const ids = (await commands.taskCheckpoints("task-32")).map((c) => c.id);
    expect(new Set(ids).size).toBe(ids.length);
  }, 10_000);

  it("offers a checkpoint that exists to a task that went in circles", async () => {
    clearMocks();
    window.history.replaceState(null, "", "/?mock=circles");
    installMockIpc();
    window.history.replaceState(null, "", "/");
    const stopped = (await commands.workNow("ws0001")).needs_you.filter((i) => i.circles);
    expect(stopped.map((i) => [i.task.key, i.circles?.steps])).toEqual([["WEB-19", 2], ["SHA-8", 0]]);
    const [first] = stopped;
    const kept = await commands.taskCheckpoints(first?.task.id ?? "");
    const place = kept.findIndex((c) => c.id === first?.circles?.checkpoint_id);
    expect(kept.length - 1 - place).toBe(2);
    await commands.taskGoBack(first?.task.id ?? "", first?.circles?.checkpoint_id ?? "", "files", null);
    const now = await commands.workNow("ws0001");
    expect(now.needs_you.filter((i) => i.circles)).toHaveLength(1);
    expect(now.paused.map((i) => [i.task.key, i.circles])).toEqual([["WEB-19", null]]);
  });

  it("goes back to the automatic claude when the path is cleared", async () => {
    await commands.settingsSetClaudePath("/opt/tools/bin/claude");
    expect(await commands.healthCheck()).toMatchObject({
      claude_override: "/opt/tools/bin/claude",
      claude: { path: "/opt/tools/bin/claude" },
    });
    await commands.settingsSetClaudePath(null);
    expect(await commands.healthCheck()).toMatchObject({
      claude_override: null,
      claude: { path: "/home/you/.local/bin/claude" },
    });
  });

  it("refuses a run id that is unsafe or already running", async () => {
    await expect(commands.debugHelloRun("../../x")).rejects.toMatchObject({ code: "invalid" });
    const first = commands.debugHelloRun("t2");
    await expect(commands.debugHelloRun("t2")).rejects.toMatchObject({ code: "invalid" });
    expect((await first).run_id).toBe("t2");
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
    await expect(commands.projectList("nope")).rejects.toMatchObject({ code: "not_found" });
  });

  it("keeps links with the refusals of the backend", async () => {
    const all = await commands.projectList("ws0001");
    const named = (name: string) => all.find((p) => p.project.name === name)?.project.id ?? "";
    const before = await commands.linkList("ws0001");
    const api = before.find((l) => l.kind === "api");
    expect(api?.tasks.map((t) => t.key)).toEqual(["BIL-32", "WEB-23"]);

    const draft: LinkDraft = { from_id: named("billing-api"), to_id: named("web-app"), kind: "api", title: " Orders ", note: "", task_ids: [] };
    const added = await commands.linkCreate(draft);
    expect(added.title).toBe("Orders");
    const stranger = (await commands.projectList((await commands.workspaceList()).at(-1)?.id ?? ""))[0]?.project.id ?? "";
    const wrong: Partial<LinkDraft>[] = [
      { title: "invoices rest V2" }, { title: " " }, { title: "a".repeat(121) }, { note: "a".repeat(4001) },
      { to_id: draft.from_id }, { to_id: stranger }, { task_ids: ["task-MOB1"] },
    ];
    for (const change of wrong) {
      await expect(commands.linkUpdate(added.id, { ...draft, ...change })).rejects.toMatchObject({ code: "invalid" });
    }
    await expect(commands.linkCreate({ ...draft, note: `ghp_${"a1".repeat(12)}` })).rejects.toMatchObject({ code: "secret" });
    expect((await commands.linkUpdate(added.id, { ...draft, task_ids: ["task-34"] })).tasks[0]?.key).toBe("BIL-34");

    await commands.linkDelete(added.id);
    await expect(commands.linkDelete(added.id)).rejects.toMatchObject({ code: "not_found" });
    expect(await commands.linkList("ws0001")).toEqual(before);
    await commands.projectDelete(named("web-app"));
    expect(await commands.linkList("ws0001")).toHaveLength(before.length - 2);
  });

  it("suggests links that were found, until they are decided", async () => {
    const links = await commands.linkList("ws0001");
    const [first] = await commands.linkFound("ws0001");
    const { found } = await commands.linkDetect("ws0001");
    expect(found).toHaveLength(2);
    expect(found[0]).toEqual(first);
    const kept = await commands.linkKeep(found[0]?.id ?? "");
    expect(kept).toMatchObject({ title: "Invoices REST", kind: "api", note: "", tasks: [] });
    await commands.linkDismiss(found[1]?.id ?? "");
    expect((await commands.linkDetect("ws0001")).found).toEqual([]);
    expect(await commands.linkList("ws0001")).toHaveLength(links.length + 1);
    await expect(commands.linkKeep(found[0]?.id ?? "")).rejects.toMatchObject({ code: "not_found" });
  });

  it("commits a new file that may hold secrets only when it is named as known", async () => {
    clearMocks();
    window.history.replaceState(null, "", "/?mock=secret");
    installMockIpc();
    window.history.replaceState(null, "", "/");
    const look = await commands.gitLook("pr0004");
    expect(look.files.filter((f) => f.may_hold_secrets).map((f) => f.path)).toEqual(["test/server.key"]);
    const commit = (known: string[]) => commands.gitCommit("pr0004", ["test/server.key"], "chore: a key", look.stamp, known);
    await expect(commit([])).rejects.toMatchObject({ code: "invalid" });
    await expect(commit(["test/server.key"])).resolves.toBe("c0ffee1");
  });
});
