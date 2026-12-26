import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { HashRouter } from "react-router";
import { Toaster } from "sonner";
import { App } from "./App";
import { CloseQuestion } from "./frame/CloseQuestion";
import { mayRetry } from "./lib/errors";
import { followMotion } from "./lib/motionChoice";
import "./styles/index.css";

const queryClient = new QueryClient({
  defaultOptions: {
    // Data is local: refetch on demand and on Tauri events, not on focus, and never wait for a network.
    queries: { refetchOnWindowFocus: false, retry: mayRetry, networkMode: "always" },
    mutations: { networkMode: "always" },
  },
});

const root = document.getElementById("root");
if (!root) throw new Error("Missing #root element");

// Browser-only mock backend for design work and the smoke test. The dynamic
// import keeps it out of production bundles.
if (import.meta.env.VITE_LODESTONE_MOCK === "1") {
  const { installMockIpc } = await import("./mock/ipc");
  installMockIpc();
}

followMotion();

createRoot(root).render(
  <StrictMode>
    <QueryClientProvider client={queryClient}>
      <HashRouter>
        <App />
      </HashRouter>
      <CloseQuestion />
      <Toaster position="bottom-right" toastOptions={{ unstyled: true, classNames: { toast: "toast" } }} />
    </QueryClientProvider>
  </StrictMode>,
);
