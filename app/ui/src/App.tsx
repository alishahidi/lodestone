import { DebugScreen } from "./screens/DebugScreen";

/** Root component. Until phase 4 lands the real layout, it shows the debug screen. */
export function App() {
  return (
    <main className="min-h-screen bg-neutral-950 text-neutral-100">
      <DebugScreen />
    </main>
  );
}
