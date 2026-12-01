/**
 * A client address of its own for one scenario. The E2E API trusts the static server as its
 * reverse proxy (`TRUSTED_PROXY_CIDRS` in `playwright.config.ts`), so it reads the client address
 * from `X-Forwarded-For`, as behind a real proxy. A scenario that asks for password reset emails
 * sends one of these, so the per-address limit (20 reset requests per hour, spec §7.4) counts that
 * scenario alone, as it counts one person's browser, and never what earlier runs or other projects
 * asked for. The per-account limit (3 per hour) is never reached because every scenario resets the
 * password of a user it created.
 */
import type { Page } from "@playwright/test";

import { randomInt } from "node:crypto";

/** A random address in 198.18.0.0/15, the block reserved for benchmark tests (RFC 2544). */
export function testClientAddress(): string {
  return `198.${18 + randomInt(2)}.${randomInt(256)}.${1 + randomInt(254)}`;
}

/** Sends every request of `page` as coming from one test client address. */
export async function useOwnClientAddress(page: Page): Promise<string> {
  const address = testClientAddress();
  await page.setExtraHTTPHeaders({ "x-forwarded-for": address });
  return address;
}
