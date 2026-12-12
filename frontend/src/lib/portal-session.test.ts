import { afterEach, describe, expect, it, vi } from "vitest";

const RECORD = { organizationSlug: "acme", organizationName: "Acme Ltd", businessUnitName: "Acme Sao Paulo Unit" };

/** A browser whose `localStorage` refuses every write and whose cookie jar keeps one path's cookies. */
function stubBrowser({ refuseCookies = false } = {}) {
  const jar = new Map<string, string>();
  vi.stubGlobal("window", {
    location: { protocol: "https:" },
    localStorage: {
      getItem: () => null,
      setItem: () => {
        throw new DOMException("Storage quota exceeded", "QuotaExceededError");
      },
      removeItem: () => {
        throw new DOMException("Storage refused", "SecurityError");
      },
    },
  });
  vi.stubGlobal("document", {
    get cookie() {
      return [...jar].map(([name, value]) => `${name}=${value}`).join("; ");
    },
    set cookie(line: string) {
      if (refuseCookies) {
        return;
      }
      const [pair = "", ...attributes] = line.split("; ");
      const [name = "", value = ""] = pair.split("=");
      expect(attributes).toEqual(expect.arrayContaining(["Path=/privacy", "SameSite=Strict", "Secure"]));
      if (attributes.includes("Max-Age=0")) {
        jar.delete(name);
      } else {
        jar.set(name, value);
      }
    },
  });
  return jar;
}

/** The module as a freshly loaded page sees it: nothing in memory. */
async function loadPage() {
  vi.resetModules();
  return import("./portal-session");
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("portal session record", () => {
  it("survives a reload when storage refuses writes", async () => {
    stubBrowser();
    (await loadPage()).recordPortalSession(RECORD);

    expect((await loadPage()).readPortalSessionRecord()).toEqual(RECORD);
  });

  it("is gone after a reload once the session ended", async () => {
    stubBrowser();
    const signedIn = await loadPage();
    signedIn.recordPortalSession(RECORD);
    signedIn.clearPortalSessionRecord();

    expect(signedIn.readPortalSessionRecord()).toBeNull();
    expect((await loadPage()).readPortalSessionRecord()).toBeNull();
  });

  it("keeps the sign-in tab's own record when the browser refuses the cookie", async () => {
    const jar = stubBrowser({ refuseCookies: true });
    const signedIn = await loadPage();
    signedIn.recordPortalSession(RECORD);

    expect(jar.size).toBe(0);
    expect(signedIn.readPortalSessionRecord()).toEqual(RECORD);
  });

  it("ignores a cookie value it did not write", async () => {
    const jar = stubBrowser();
    jar.set("talvoro_portal_session", encodeURIComponent('{"organizationSlug":1}'));

    expect((await loadPage()).readPortalSessionRecord()).toBeNull();
  });
});
