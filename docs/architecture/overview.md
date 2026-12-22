# Lodestone architecture

Lodestone is a Tauri 2 desktop app. A Rust core (Cargo workspace) drives the local `claude` CLI headless; a React UI shows and controls everything.

## Crates (dependencies point downward only)

```
lodestone-domain        pure types, state machines, plan checks (no IO, no async)
   ↑
lodestone-store         SQLite (sqlx), migrations, repositories, event log
   ↑
lodestone-git  lodestone-runner  lodestone-context  lodestone-budget
lodestone-guard  lodestone-skills  lodestone-mcp
   ↑
lodestone-planner       planning runs: prompts, checked answers
   ↑
lodestone-orchestrator  scheduler, task loop, verifier, retries
   ↑
app/src-tauri           thin shell: commands + events
```

Binaries: `bins/lodestone-hook` (Claude Code hook handler) and `bins/lodestone-mcp-server` (stdio MCP server), shipped as Tauri sidecars.

The rest of this document fills in as phases land.
