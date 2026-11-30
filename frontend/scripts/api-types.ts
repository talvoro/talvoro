/**
 * Generates the frontend's API types from the committed OpenAPI document (spec section 5.8).
 *
 * `pnpm --dir frontend generate:api` writes the result to `src/lib/api-types.gen.ts`, and
 * `tests/api-types.test.ts` regenerates it in memory to fail the frontend check on drift. Both use
 * this one function, so the check compares exactly what the script would write.
 */

import openapiTS, { astToString } from "openapi-typescript";

import { readFile } from "node:fs/promises";
import { join } from "node:path";

const FRONTEND_ROOT = join(import.meta.dirname, "..");

/** The document the API serves and commits (`ats-api openapi`). */
export const OPENAPI_DOCUMENT = join(FRONTEND_ROOT, "..", "openapi", "openapi.json");

/** The committed output. It is generated, never edited by hand, and Biome skips it. */
export const GENERATED_API_TYPES = join(FRONTEND_ROOT, "src", "lib", "api-types.gen.ts");

/** The command that brings the committed output back in line with the document. */
export const REGENERATE_COMMAND = "pnpm --dir frontend generate:api";

/** The first line of the output, so a reader knows where the file comes from. */
export const GENERATED_HEADER = `// Generated from openapi/openapi.json by \`${REGENERATE_COMMAND}\`. Do not edit by hand.\n\n`;

/**
 * Returns the TypeScript for an OpenAPI document. The output depends only on the document's
 * contents: no timestamp, path, or tool version is written into it.
 */
export async function generateApiTypes(documentJson?: string): Promise<string> {
  const document = documentJson ?? (await readFile(OPENAPI_DOCUMENT, "utf8"));
  const ast = await openapiTS(document, { silent: true });
  return GENERATED_HEADER + astToString(ast);
}
