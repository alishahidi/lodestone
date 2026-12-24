/** The user's own folder in the browser's stand-in. Nothing here is git. */
import type { Finish, GitLook, GitNow, GitWords } from "@/bindings";
import type { Known } from "./branches";
import { err } from "./library";

type Args = Record<string, unknown>;

interface Folder {
  files: string[];
  unpushed: number;
  ahead: number;
  target: string | null;
  last: string[];
  /** The files of the last commit, while it can be taken back. */
  undo: string[] | null;
}

/** The folder of each project. */
export type MockGit = Map<string, Folder>;

const branch = "feat/login";
const patches: Record<string, string> = {
  "src/user/name.ts": "diff --git a/src/user/name.ts b/src/user/name.ts\n--- a/src/user/name.ts\n+++ b/src/user/name.ts\n@@ -1,2 +1,3 @@\n export const rename = (user, name) => {\n-  user.name = name;\n+  user.name = name.trim();\n+  user.changedAt = Date.now();\n",
  "test/name.test.ts": "diff --git a/test/name.test.ts b/test/name.test.ts\nnew file mode 100644\n--- /dev/null\n+++ b/test/name.test.ts\n@@ -0,0 +1 @@\n+it(\"trims a name\", () => expect(rename({}, \" Ada \")).toBe(\"Ada\"));\n",
};

function nowOf(f: Folder, known: Known[]): GitNow {
  const about = known.find((k) => k.name === branch);
  const has = about?.pr_url != null;
  const beside = !f.target ? "choose_target" : f.unpushed ? "push" : f.ahead && !has ? "pull_request" : "nothing";
  return {
    branch, is_shared: false, target: f.target ? { value: f.target, why: "you chose it" } : null, targets: ["develop", "main"],
    finish: { value: "pull_request" satisfies Finish, why: "12 of its last changes came by pull request" },
    changed: f.files.length, remote: "origin", unpushed: f.unpushed, incoming: 0, ahead: f.target ? f.ahead : null, behind: f.target ? 3 : null,
    target_unpushed: 0, middle: null, pr_url: about?.pr_url ?? null, pr_state: about?.pr_state ?? null, undoable: f.undo && "c0ffee1", next: f.files.length ? "look" : beside, beside,
  };
}

/** Answers the commands about the user's folder. */
export function handleGit(all: MockGit, known: Known[], projectId: string, cmd: string, a: Args): unknown {
  const f = all.get(projectId) ?? { files: Object.keys(patches), unpushed: 0, ahead: 0, target: "develop", last: ["feat(user): show the name"], undo: null };
  all.set(projectId, f);
  switch (cmd) {
    case "git_now":
      return nowOf(f, known);
    case "git_look":
      return {
        files: f.files.map((path) => ({ path, is_new: path.startsWith("test/"), is_deleted: false, is_repository: false })),
        patch: f.files.map((p) => patches[p]).join(""), cut: false, stamp: "5ca1ab1e", style: f.last,
      } satisfies GitLook;
    case "git_commit": {
      const paths = a.paths as string[];
      f.files = f.files.filter((p) => !paths.includes(p));
      f.last = [String(a.message).split("\n")[0]!, ...f.last];
      f.unpushed += 1;
      f.ahead += 1;
      f.undo = paths;
      return "c0ffee1";
    }
    case "git_commit_words":
      return { title: "fix(user): trim a name", text: "" } satisfies GitWords;
    case "git_undo_commit":
      if (!f.undo) throw err("git", "That commit is not the last one any more, or it was pushed already. Nothing was undone.");
      f.files = Object.keys(patches).filter((p) => f.files.includes(p) || f.undo?.includes(p));
      f.last = f.last.slice(1);
      f.unpushed -= 1;
      f.ahead -= 1;
      f.undo = null;
      return null;
    case "git_push":
      f.unpushed = 0;
      f.undo = null;
      return null;
    case "git_target":
      f.target = String(a.target);
      return null;
    default:
      throw err("unknown", `The stand-in does not know ${cmd}.`);
  }
}
