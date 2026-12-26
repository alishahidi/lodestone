import type { IconName } from "@/components/Icon";

/** The workspace's sections. */
export const sections: {
  label: string;
  icon: IconName;
  path: (ws: string) => string;
  count?: "projects" | "running" | "inbox";
}[] = [
  { label: "Home", icon: "home", path: (ws) => `/w/${ws}` },
  { label: "Requests", icon: "send", path: (ws) => `/w/${ws}/requests` },
  { label: "Projects", icon: "folder", path: (ws) => `/w/${ws}/projects`, count: "projects" },
  { label: "Live", icon: "activity", path: (ws) => `/w/${ws}/live`, count: "running" },
  { label: "Board", icon: "kanban", path: (ws) => `/w/${ws}/board` },
  { label: "Inbox", icon: "inbox", path: (ws) => `/w/${ws}/inbox`, count: "inbox" },
  { label: "Library", icon: "library", path: (ws) => `/w/${ws}/library` },
  { label: "Links", icon: "links", path: (ws) => `/w/${ws}/links` },
  { label: "Budget", icon: "gauge", path: (ws) => `/w/${ws}/budget` },
  { label: "Reports", icon: "report", path: (ws) => `/w/${ws}/reports` },
];
