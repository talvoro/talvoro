/**
 * The portal session as every tab of the browser sees it (consent, privacy, and AI audit spec §7.3,
 * §7.5, §7.6). The portal cookie is shared by every tab, so a sign-in, a sign-out, or an erasure in
 * one tab changes the candidate every other tab acts for.
 *
 * - `announcePortalSessionChange` tells the other tabs, through a `BroadcastChannel`, or through a
 *   `storage` event where the browser has none. A tab never hears its own announcement.
 * - The organization a session was opened for is recorded at sign-in, in a cookie every tab reads:
 *   its slug, from the portal address the magic link opened, and the controller's names from the
 *   API's answer. The overview (`PortalMe`) names no slug, so this is how a page learns whether the
 *   session belongs to the organization of its own address. No personal data is stored: only the
 *   organization's names.
 */

/** The channel's name, and the `storage` key of the fallback. */
const CHANNEL_NAME = "talvoro-portal-session";
const EVENT_KEY = "talvoro.portal.session-event";
/**
 * The organization record is a first-party cookie, not `localStorage`: a browser that refuses
 * storage writes still keeps cookies (it could not hold the portal session otherwise), so the record
 * survives a reload. It names only the organization, never the candidate.
 */
const RECORD_COOKIE = "talvoro_portal_session";
const RECORD_COOKIE_PATH = "/privacy";

/** The organization a portal session was opened for. */
export type PortalSessionRecord = {
  organizationSlug: string;
  organizationName: string;
  businessUnitName: string;
};

let currentRecord: PortalSessionRecord | null = null;
// A failed write or removal can leave an older record in storage.
let useInMemoryRecord = false;
let channel: BroadcastChannel | null | undefined;

function sessionChannel(): BroadcastChannel | null {
  if (channel === undefined) {
    channel =
      typeof window !== "undefined" && typeof BroadcastChannel === "function"
        ? new BroadcastChannel(CHANNEL_NAME)
        : null;
  }
  return channel;
}

function storage(): Storage | null {
  try {
    return typeof window === "undefined" ? null : window.localStorage;
  } catch {
    // Storage the browser refuses (a privacy setting) is the same as no storage.
    return null;
  }
}

/** Tells the other tabs that the portal session changed: a sign-in, a sign-out, or an erasure. */
export function announcePortalSessionChange(): void {
  const broadcast = sessionChannel();
  try {
    storage()?.setItem(EVENT_KEY, crypto.randomUUID());
  } catch {
    // The broadcast still works if storage is unavailable.
  }
  broadcast?.postMessage("changed");
}

/** The most recent session change, including one whose browser event is still queued. */
export function readPortalSessionVersion(): string | null {
  try {
    return storage()?.getItem(EVENT_KEY) ?? null;
  } catch {
    return null;
  }
}

/** Calls `onChange` whenever another tab announces a session change. Returns the unsubscribe. */
export function subscribePortalSessionChanges(onChange: () => void): () => void {
  const broadcast = sessionChannel();
  const onMessage = () => {
    forgetInMemoryPortalSessionRecord();
    onChange();
  };
  const onStorage = (event: StorageEvent) => {
    if (!broadcast && event.key === EVENT_KEY) {
      onMessage();
    }
  };
  broadcast?.addEventListener("message", onMessage);
  window.addEventListener("storage", onStorage);
  return () => {
    broadcast?.removeEventListener("message", onMessage);
    window.removeEventListener("storage", onStorage);
    // Outside the portal, this tab can no longer observe session changes.
    forgetInMemoryPortalSessionRecord();
  };
}

/** Records the organization a session was just opened for. */
export function recordPortalSession(record: PortalSessionRecord): void {
  currentRecord = record;
  writeRecordCookie(JSON.stringify(record));
  // A browser that refused the cookie keeps the record of this tab's successful sign-in.
  useInMemoryRecord = readRecordCookie() === null;
}

/** Discards this tab's fallback without removing another tab's persisted record. */
export function forgetInMemoryPortalSessionRecord(): void {
  currentRecord = null;
}

/** Forgets the organization of a session that ended. */
export function clearPortalSessionRecord(): void {
  forgetInMemoryPortalSessionRecord();
  writeRecordCookie(null);
  // Keep the cleared in-memory value instead of reading a record the browser did not remove.
  useInMemoryRecord = readRecordCookie() !== null;
}

/** The organization the current session was opened for, or `null` when none was recorded. */
export function readPortalSessionRecord(): PortalSessionRecord | null {
  if (useInMemoryRecord || typeof document === "undefined") {
    return currentRecord;
  }
  const raw = readRecordCookie();
  if (raw === null) {
    return null;
  }
  try {
    const value: unknown = JSON.parse(raw);
    if (
      typeof value === "object" &&
      value !== null &&
      "organizationSlug" in value &&
      "organizationName" in value &&
      "businessUnitName" in value &&
      typeof value.organizationSlug === "string" &&
      typeof value.organizationName === "string" &&
      typeof value.businessUnitName === "string"
    ) {
      return {
        organizationSlug: value.organizationSlug,
        organizationName: value.organizationName,
        businessUnitName: value.businessUnitName,
      };
    }
  } catch {
    // A value this code did not write is no record.
  }
  return null;
}

/**
 * Writes the record cookie, or expires it for `null`. The browser sends it only with the portal's
 * own pages on this site, never to the API, and it ends with the browser session at the latest.
 */
function writeRecordCookie(value: string | null): void {
  if (typeof document === "undefined") {
    return;
  }
  const secure = window.location.protocol === "https:" ? "; Secure" : "";
  const expiry = value === null ? "; Max-Age=0" : "";
  try {
    // biome-ignore lint/suspicious/noDocumentCookie: the write must be synchronous, so it is read back before the sign-in is announced; the Cookie Store API is asynchronous and missing in some browsers.
    document.cookie = `${RECORD_COOKIE}=${encodeURIComponent(value ?? "")}; Path=${RECORD_COOKIE_PATH}; SameSite=Strict${secure}${expiry}`;
  } catch {
    // A browser that refuses the cookie is read back as having none.
  }
}

/** The record cookie's decoded value, or `null` when there is none. */
function readRecordCookie(): string | null {
  if (typeof document === "undefined") {
    return null;
  }
  let cookies: string;
  try {
    cookies = document.cookie;
  } catch {
    return null;
  }
  for (const entry of cookies.split(";")) {
    const [name, ...rest] = entry.trim().split("=");
    if (name === RECORD_COOKIE) {
      const value = rest.join("=");
      if (!value) {
        return null;
      }
      try {
        return decodeURIComponent(value);
      } catch {
        return null;
      }
    }
  }
  return null;
}
