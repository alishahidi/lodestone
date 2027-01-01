// Work that opens a page when it ends, in the whole app: it leads on who still waits there, and never pulls back who left.
import { clearMocks } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, configure, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HashRouter } from "react-router";
import { Toaster } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { App } from "./App";
import { commands } from "./bindings";
import { installMockIpc } from "./mock/ipc";
import { useBox } from "./stores/box";
import { useInboxStore } from "./stores/inbox";
import { usePlanning } from "./stores/planning";
import { useTalks } from "./stores/talks";
import { useUnderstood } from "./stores/understood";

const HOME = "/w/ws0001";
const INBOX = `${HOME}/inbox`;
const ELSEWHERE = `#${HOME}/reports`;

const button = (name: string | RegExp) => screen.findByRole("button", { name });
const click = async (name: string | RegExp) => userEvent.click(await button(name));
const type = async (label: string | RegExp, words: string) => userEvent.type(await screen.findByRole("textbox", { name: label }), words);
const wait = (ms: number) => act(() => new Promise((done) => setTimeout(done, ms)));
/** The one project that these tests work in, trusted already. */
const project = async () => {
  const id = (await commands.projectList("ws0001")).find((p) => p.project.name === "billing-api")!.project.id;
  await commands.projectTrust(id);
  return id;
};

interface Case {
  name: string;
  /** Where it begins. */
  at: () => Promise<string>;
  /** The command that takes its time. */
  slow: keyof typeof commands;
  /** What it answers, when that is not what the stand-in says. */
  answer?: (...a: never[]) => Promise<unknown>;
  begin: () => Promise<unknown>;
  /** Nothing is there yet, as on the first day. */
  isNew?: boolean;
  /** Where it leads who stays. */
  to: RegExp;
}

const cases: Case[] = [
  {
    name: "a wish in the Library", at: async () => `${HOME}/library`, slow: "inboxWish", to: /\/inbox\/.+/,
    begin: async () => (await type("Tell Lodestone what to change", "Make it shorter"), await click("Show me the change")),
  },
  { name: "Align everything", at: async () => INBOX, slow: "inboxAlign", to: /\/inbox\/.+/, begin: () => click("Align everything") },
  {
    name: "something new in the Inbox", at: async () => INBOX, slow: "inboxAdd", to: /\/inbox\/.+/,
    begin: async () => (await type("Or paste text", "Never log a name."), await click("Read and propose")),
  },
  {
    name: "a deleted drop", slow: "inboxDelete", to: /\/inbox$/,
    at: async () => `${INBOX}/${(await commands.inboxList("ws0001")).find((e) => e.dropped.name === "architecture-chat.txt")!.dropped.id}`,
    begin: async () => (await click("Delete"), await click("Delete it now")),
  },
  {
    name: "empty documents", at: async () => `/p/${await project()}/docs`, slow: "docSave", to: /doc=.*invoice/,
    begin: async () => (await click("New documents"), await type("Titles", "How to pay an invoice"), await click("Make it empty")),
  },
  {
    name: "documents by Claude Code", at: async () => `/p/${await project()}/docs`, slow: "requestDo", to: /task=/,
    begin: async () => (await click("New documents"), await type("Titles", "How to pay an invoice"), await click("Let Claude Code write it")),
  },
  {
    name: "a request in the box", at: async () => `/p/${await project()}`, slow: "walkStart", to: /\/request\//,
    begin: async () => (useBox.setState({ mode: "answer" }), await type(/./, "How does the login work"), await click("Get the answer")),
  },
  {
    name: "a talk from the box", at: async () => `/p/${await project()}`, slow: "walkTalk", to: /\/request\//,
    begin: async () => (useBox.setState({ mode: "talk" }), await type(/./, "How does the login work"), await click("Talk")),
  },
  {
    name: "a plan from the box", at: async () => `/p/${await project()}`, slow: "walkPlan", to: /\/request\//,
    begin: async () => (await type(/./, "Look at the login"), await click("Other ways"), userEvent.click(await screen.findByRole("menuitem", { name: /^Plan it/ }))),
  },
  {
    name: "a rule from the box", at: async () => `/p/${await project()}`, slow: "inboxWish", to: /\/inbox\/.+/,
    begin: async () => (await type(/./, "new rule: never log a name"), await click("Change the rules"), await click("Show me the change")),
  },
  {
    name: "another way in a talk", slow: "walkTalk", to: /\/request\/(?!walk1\b)/,
    at: async () => {
      const { walk } = await commands.walkTalk(await project(), "How does the login work", {} as never);
      useTalks.setState({ another: { [walk.id]: { after: "", label: "How does the login work" } } });
      useBox.setState({ mode: "talk" });
      return `/p/${walk.project_id}/request/${walk.id}`;
    },
    begin: async () => (await type(/What|Write|comes next/, "And the other one"), await click("Talk")),
  },
  {
    name: "a talk for the bin", slow: "walkBin", to: /\/requests$/,
    at: async () => {
      const { walk } = await commands.walkTalk(await project(), "How does the login work", {} as never);
      return `/p/${walk.project_id}/request/${walk.id}`;
    },
    begin: () => click("Put this talk into the bin"),
  },
  {
    name: "a dismissed message", slow: "messageDismiss", to: /\/inbox$/,
    at: async () => `${INBOX}?message=${(await commands.messageList("ws0001")).find((m) => m.state === "held")!.id}`,
    begin: () => click("Dismiss"),
  },
  {
    name: "a new workspace task", at: async () => `${HOME}/changes/new`, slow: "changeCreate", to: /\/changes\/ch/,
    begin: async () => {
      await type("What should change across your projects?", "Show the currency in billing-api and web-app");
      await click(/^Plan/);
    },
  },
  {
    name: "a deleted workspace task", slow: "changeDelete", to: /\/ws0001(\/requests|\/overview)?$/,
    at: async () => `${HOME}/changes/${(await commands.changeCreate("ws0001", "Show the currency", [await project()])).id}`,
    begin: async () => (await click("Delete"), await click("Delete it now")),
  },
  {
    name: "an own layout", at: async () => `/p/${await project()}/docs`, slow: "docSave", to: /doc=.*layouts/,
    begin: async () => (await click("New documents"), await click("Make this layout your own")),
  },
  {
    name: "an own version of a rule", slow: "libraryOverride", to: /item=/,
    at: async () => `/p/${await project()}/library?kind=rule`,
    begin: async () => (await type("Content", " Always."), await click("Save")),
  },
  {
    name: "a deleted branch", slow: "branchDelete", to: /at=feat%2Flogin/,
    at: async () => {
      const id = await project();
      await commands.branchCreate(id, "feat/old", "main", "keep");
      return `/p/${id}/branches?at=feat%2Fold`;
    },
    begin: async () => (await click("Delete feat/old"), await click(/Delete (anyway|it now)$/)),
  },
  {
    name: "a first project", at: async () => "/setup", slow: "projectCreateFirst", to: /^#\/p\/.+\/plan$/, isNew: true,
    begin: async () => (await click("Continue"), await type("Folder", "/srv/billing-api"), await click("Add this project")),
  },
  {
    name: "a setup that is taken over", at: async () => "/setup", slow: "libraryTake", to: /\/library$/,
    begin: async () => (await click("Continue"), await click("Choose folder"), await click(/^Add \d+ items$/)),
  },
  {
    name: "a merge that does not fit", slow: "branchMerge", to: /\/code$/,
    at: async () => `/p/${await project()}/branches?at=lodestone%2Fsafer-invoices-4f9d`,
    answer: (id: string) => commands.gitGet(id, "develop", null, false),
    begin: async () => (await click(/^Merge lodestone.* into/), await click(/Merge it now$/)),
  },
];

/** Holds a command back until it is told to answer. */
function hold<K extends keyof typeof commands>(name: K, answer?: Case["answer"]) {
  const real = (answer ?? commands[name]) as (...a: unknown[]) => Promise<unknown>;
  let free = () => {};
  const gate = new Promise<void>((done) => (free = done));
  const spy = vi.spyOn(commands, name).mockImplementation((async (...a: unknown[]) => (await gate, real(...a))) as never);
  return { spy, free };
}

async function begin({ at, slow, answer, begin, isNew }: Case) {
  window.history.replaceState(null, "", isNew ? "/?mock=empty" : "/");
  installMockIpc();
  const from = await at();
  window.location.hash = from;
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <HashRouter><App /></HashRouter>
      <Toaster />
    </QueryClientProvider>,
  );
  const held = hold(slow, answer);
  await begin();
  await waitFor(() => expect(held.spy).toHaveBeenCalled());
  return held;
}

configure({ asyncUtilTimeout: 4000 });
beforeEach(() => {
  localStorage.setItem("lodestone.earlySeen", "1");
  useInboxStore.setState({ drafts: {}, edits: {}, runs: {}, open: null, wishes: {} });
  usePlanning.setState({ texts: {} });
  useUnderstood.setState({ known: {}, edited: {} });
  useBox.setState({ mode: "ask", picked: {}, about: {} });
  useTalks.setState({ another: {}, queued: {} });
});
afterEach(async () => {
  cleanup();
  await wait(0);
  vi.restoreAllMocks();
  clearMocks();
  window.location.hash = "";
});

it.each(cases)("$name leads on who waits for it", async (one) => {
  const held = await begin(one);
  held.free();
  await waitFor(() => expect(window.location.hash).toMatch(one.to));
});

it.each(cases)("$name never brings back who went elsewhere", async (one) => {
  const held = await begin(one);
  // The address is a new one already, and the old page still stands there for a moment.
  window.history.pushState(null, "", ELSEWHERE);
  held.free();
  await wait(400);
  expect(window.location.hash).toBe(ELSEWHERE);
});
