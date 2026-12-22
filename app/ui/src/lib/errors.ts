import type { AppError } from "@/bindings";

/** True when a rejected command value is the backend's structured error. */
export function isAppError(e: unknown): e is AppError {
  return typeof e === "object" && e !== null && "code" in e && "message" in e;
}

/** A readable message for any rejected command, never a raw debug string. */
export function errorMessage(e: unknown): string {
  if (isAppError(e)) return e.message;
  if (e instanceof Error) return e.message;
  if (typeof e === "string") return e;
  return "Something went wrong.";
}

/** Technical details, if the error has any. */
export function errorDetails(e: unknown): string | null {
  return isAppError(e) ? (e.details ?? null) : null;
}
