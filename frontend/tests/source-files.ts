import { readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";

export const FRONTEND_ROOT = join(import.meta.dirname, "..");
export const SRC_ROOT = join(FRONTEND_ROOT, "src");

/** Every file under `dir`, as paths relative to the frontend root. */
export function listFiles(dir: string): string[] {
  return readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => relative(FRONTEND_ROOT, join(entry.parentPath, entry.name)))
    .sort();
}

export function readSource(path: string): string {
  return readFileSync(join(FRONTEND_ROOT, path), "utf8");
}
