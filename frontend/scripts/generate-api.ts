/**
 * Writes `src/lib/api-types.gen.ts` from `../openapi/openapi.json`.
 *
 * Usage: pnpm --dir frontend generate:api
 */

import { GENERATED_API_TYPES, generateApiTypes } from "./api-types.ts";
import { writeFile } from "node:fs/promises";
import { relative } from "node:path";

await writeFile(GENERATED_API_TYPES, await generateApiTypes());
console.log(`Wrote ${relative(process.cwd(), GENERATED_API_TYPES)}`);
