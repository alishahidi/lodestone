import source from "../install/install.sh?raw";

const PLACE = 'REPO="${LODESTONE_REPO:-}"';

/** `install.sh` with the repository filled in. Without one it says that Lodestone is not released, and does nothing. */
export function installScript(repository: string | null): string {
  if (!source.includes(PLACE)) throw new Error(`install.sh has no line ${PLACE} any more.`);
  return source.replace(PLACE, `REPO="\${LODESTONE_REPO:-${repository ?? ""}}"`);
}
