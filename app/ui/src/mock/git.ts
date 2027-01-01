/** The user's own folder in the browser's stand-in. Nothing here is git. */
import type { Check, Decision, Explained, Finish, GitLook, GitNow, GitWords, MergeDraft, Project, ProjectFacts, QuotedRule } from "@/bindings";
import { hereOf, type Known } from "./branches";
import { changedFiles, handleCode, lookStamp, newFiles, patchOf, type Files } from "./code";
import { err } from "./library";

type Args = Record<string, unknown>;

interface Folder {
  files: Files;
  unpushed: number;
  ahead: number;
  target: string | null;
  last: string[];
  /** What was committed before the last commit, while it can be taken back. */
  undo: Files["committed"] | null;
  /** How many commits the target has that are not here. */
  behind: number;
  incoming: number;
  /** The merge that is not decided yet. */
  merge: MergeDraft | null;
  /** The last commit is a merge. */
  isMerged: boolean;
}

/** The folder of each project. */
export type MockGit = Map<string, Folder>;

const branch = "feat/login";

const part = (before: string, ours: string, theirs: string, after: string) => [{ same: before }, { place: { base: "", ours, theirs, ours_is_there: true, theirs_is_there: true } }, { same: after }];

/** What comes from another branch does not fit here, so that the places to decide can be seen. */
export const clash = (from: string, into = branch): MergeDraft => ({
  from, remote: "origin", into, ours: "a11ce00", theirs: "b0b0000", decisions: [], explained: [],
  files: [
    { path: "src/user/name.ts", is_whole: false, parts: part("export const rename = (user, name) => {\n", "  user.name = name.trim();\n", "  user.name = name.normalize();\n", "};\n") },
    { path: "src/user/old.ts", is_whole: true, parts: [{ place: { base: "export {};\n", ours: "", theirs: "export const old = 1;\n", ours_is_there: false, theirs_is_there: true } }] },
  ],
});

const explained: Explained[] = [
  { place: 0, ours_wanted: "Removes spaces around the name.", theirs_wanted: "Writes letters with accents in one way.", text: "  user.name = name.trim().normalize();\n", why: "Both can be done one after the other.", is_sure: true },
  { place: 1, ours_wanted: "Deletes a file that nobody uses.", theirs_wanted: "Adds a value to it.", text: "", why: "Look whether something uses the new value.", is_sure: false },
];

/** What the stand-in knows about how a project works. What the user says counts more. */
function factsOf({ settings }: Project): ProjectFacts {
  const own = settings.branches ?? {};
  const fact = <T>(said: T | null | undefined, value: T, why: string) => (said ? { value: said, why: "you said it" } : { value, why });
  return {
    main: fact(own.main, "main", "the remote says so"),
    target: own.target ? { value: own.target, why: "you said it" } : null,
    base: fact(own.base, "develop", "most branches begin there"),
    finish: fact<Finish>(own.finish, "pull_request", "12 of its last changes came by pull request"),
    pattern: fact(own.pattern, "{type}/{name}", "9 of 11 branches are named so"),
    shared: [{ value: "main", why: "the remote says so" }, ...(own.protected ?? []).map((value) => ({ value, why: "you said it" }))],
    style: ["feat(user): show the name", "fix(user): trim it"],
    template: ".github/pull_request_template.md",
    rule_files: ["CONTRIBUTING.md"],
    branches: ["develop", "feat/login", "main"],
  };
}

function nowOf(f: Folder, known: Known[]): GitNow {
  const branch = hereOf(known);
  const about = known.find((k) => k.name === branch);
  const has = about?.pr_url != null;
  const changed = changedFiles(f.files).length;
  const beside = !f.target ? "choose_target" : f.unpushed ? "push" : f.ahead && !has ? "pull_request" : "nothing";
  return {
    branch, is_shared: false, target: f.target ? { value: f.target, why: "you chose it" } : null, targets: ["develop", "main"],
    finish: { value: "pull_request" satisfies Finish, why: "12 of its last changes came by pull request" },
    changed: changed, remote: "origin", unpushed: f.unpushed, incoming: f.incoming, ahead: f.target ? f.ahead : null, behind: f.target ? f.behind : null,
    target_unpushed: 0, middle: null, pr_url: about?.pr_url ?? null, pr_state: about?.pr_state ?? null, undoable: f.undo && "c0ffee1", undoable_merge: f.isMerged ? "c0ffee2" : null, next: changed ? "look" : beside, beside,
  };
}

/** Answers the commands about the user's folder. */
export function handleGit(all: MockGit, known: Known[], project: Project, mode: { isWaiting: boolean; isMany: boolean; hasSecret: boolean }, cmd: string, a: Args): unknown {
  const f = all.get(project.id) ?? { files: newFiles(mode.isMany, mode.hasSecret), unpushed: 0, ahead: 0, target: "develop", last: ["feat(user): show the name"], undo: null, behind: 3, incoming: 0, merge: null, isMerged: false };
  all.set(project.id, f);
  const draft = (): MergeDraft => {
    if (!f.merge) throw err("invalid", "No merge waits for you here any more.");
    return f.merge;
  };
  if (cmd.startsWith("code_") || cmd === "git_history") return handleCode(f.files, { projectId: project.id, isTrusted: Boolean(project.trusted_at), isWaiting: mode.isWaiting, here: hereOf(known) }, cmd, a);
  switch (cmd) {
    case "git_now":
      return nowOf(f, known);
    case "git_look":
      return {
        files: changedFiles(f.files), patch: patchOf(f.files), cut: false, stamp: lookStamp(f.files), style: f.last,
      } satisfies GitLook;
    case "git_commit": {
      const paths = a.paths as string[];
      const untold = changedFiles(f.files).find((one) => one.may_hold_secrets && paths.includes(one.path) && !(a.knownSecrets as string[]).includes(one.path));
      if (untold) throw err("invalid", `${untold.path} may hold secrets, and nobody said that it belongs in git. Tick it under Code if it does. Nothing was committed.`);
      if (a.stamp !== lookStamp(f.files)) throw err("git", "These files changed since you looked at them. Look at them again, then commit. Nothing was committed.");
      f.undo = { ...f.files.committed };
      for (const path of paths) f.files.committed[path] = f.files.now[path];
      f.last = [String(a.message).split("\n")[0]!, ...f.last];
      f.unpushed += 1;
      f.ahead += 1;
      f.isMerged = false;
      return "c0ffee1";
    }
    case "git_commit_words":
      return { title: "fix(user): trim a name", text: "" } satisfies GitWords;
    case "git_undo_commit":
      if (!f.undo) throw err("git", "That commit is not the last one any more, or it was pushed already. Nothing was undone.");
      f.files.committed = f.undo;
      f.last = f.last.slice(1);
      f.unpushed -= 1;
      f.ahead -= 1;
      f.undo = null;
      return null;
    case "git_push":
      if (a.name !== hereOf(known)) {
        delete known.find((k) => k.name === a.name)?.merged_into;
        return null;
      }
      f.unpushed = 0;
      f.undo = null;
      f.isMerged = false;
      return null;
    case "git_target":
      f.target = String(a.target);
      return null;
    case "git_get":
      // Only a merge into the branch in the folder is one that does not fit.
      if (a.into && a.into !== hereOf(known)) {
        const to = known.find((k) => k.name === a.into);
        // The remote does not answer for a branch with this word, as without a network.
        if (/offline/.test(`${a.from} ${a.into}`) && !a.onlyHere) throw err("beside_remote", "origin did not answer, so nobody knows whether it has something newer. Nothing was merged.");
        if (to) to.merged_into = "d00dfeed";
        return null;
      }
      if (a.from) return (f.merge = clash(String(a.from)));
      f.incoming = 0;
      return null;
    case "merge_draft":
      return f.merge;
    case "merge_decide":
      return (f.merge = { ...draft(), decisions: a.decisions as Decision[] });
    case "merge_explain":
      return (f.merge = { ...draft(), explained });
    case "merge_check":
      return [{ kind: "test", status: "passed", detail: "npm test, 3.1 s", output: null }] satisfies Check[];
    case "merge_finish":
      if (draft().decisions.length < 2) throw err("invalid", "Some places are not decided yet.");
      Object.assign(f, { merge: null, isMerged: true, undo: null, behind: 0, unpushed: f.unpushed + 1, ahead: f.ahead + 1, last: ["Merge develop", ...f.last] });
      return null;
    case "merge_drop":
      f.merge = null;
      return null;
    case "git_undo_merge":
      if (a.name && a.name !== hereOf(known)) {
        const to = known.find((k) => k.name === a.name);
        if (!to?.merged_into) throw err("git", `${String(a.name)} has newer commits, or the merge was pushed already. Nothing was undone.`);
        delete to.merged_into;
        return null;
      }
      Object.assign(f, { isMerged: false, behind: 3, unpushed: f.unpushed - 1, ahead: f.ahead - 1, last: f.last.slice(1) });
      return null;
    case "git_facts":
      return factsOf(project);
    case "git_rules":
      return [{ rule: "Commit messages are in English.", quote: "Write commit messages in English.", file: "CONTRIBUTING.md" }] satisfies QuotedRule[];
    default:
      throw err("unknown", `The stand-in does not know ${cmd}.`);
  }
}
