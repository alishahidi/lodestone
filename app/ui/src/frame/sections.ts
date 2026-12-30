import type { IconName } from "@/components/Icon";

/** The places of the workspace, in the order of the sidebar. */
export const sections: {
  label: string;
  icon: IconName;
  path: (ws: string) => string;
  count?: "projects" | "running" | "inbox";
}[] = [
  { label: "Live", icon: "activity", path: (ws) => `/w/${ws}/live`, count: "running" },
  { label: "Inbox", icon: "inbox", path: (ws) => `/w/${ws}/inbox`, count: "inbox" },
  { label: "Links", icon: "links", path: (ws) => `/w/${ws}/links` },
  { label: "Library", icon: "library", path: (ws) => `/w/${ws}/library` },
  { label: "Projects", icon: "folder", path: (ws) => `/w/${ws}/projects`, count: "projects" },
  { label: "All boards", icon: "tiles", path: (ws) => `/w/${ws}/board` },
  { label: "Overview", icon: "home", path: (ws) => `/w/${ws}/overview` },
  { label: "Budget", icon: "gauge", path: (ws) => `/w/${ws}/budget` },
  { label: "Reports", icon: "report", path: (ws) => `/w/${ws}/reports` },
];

/** The places that begin with the user: a new message, and everything that they ever asked for. */
export const own: typeof sections = [
  { label: "New", icon: "edit", path: (ws) => `/w/${ws}` },
  { label: "All my work", icon: "task", path: (ws) => `/w/${ws}/requests` },
];

/** The places of the project that is chosen in the sidebar. */
export const places: { label: string; icon: IconName; tab: string; also: string[] }[] = [
  { label: "Project", icon: "report", tab: "overview", also: ["requests", "plan", "budget", "reports", "settings", "library"] },
  { label: "Code", icon: "file", tab: "code", also: [] },
  { label: "Branches", icon: "git", tab: "branches", also: [] },
  { label: "Board", icon: "kanban", tab: "board", also: ["graph", "roadmap"] },
  { label: "Documents", icon: "library", tab: "docs", also: [] },
];
