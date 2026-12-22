/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** "1" loads the in-memory mock backend (browser only). */
  readonly VITE_LODESTONE_MOCK?: string;
}
