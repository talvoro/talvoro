import { describe, expect, it } from "vitest";

import { type ShellPageSlug, settingsPage, shellPage } from "./route-shell-page";

const SLUGS: readonly ShellPageSlug[] = [
  "jobs",
  "candidates",
  "pipeline",
  "interviews",
  "inbox",
  "documents",
  "settings.team",
];

describe("shellPage", () => {
  it("finds the nav item of every route shell", () => {
    for (const slug of SLUGS) {
      const page = shellPage(slug);
      expect(page.item.testId).toBe(`nav-${slug.replace(".", "-")}`);
      expect(page.meta.titleKey).toBe(page.item.labelKey);
    }
  });

  it("puts Workspace pages under the Workspace group and settings pages under Settings", () => {
    expect(shellPage("jobs").meta.groupKey).toBe("nav.groups.workspace");
    expect(shellPage("settings.team").meta.groupKey).toBe("nav.settings");
    expect(shellPage("settings.team").item.to).toBe("/settings/team");
  });
});

describe("settingsPage", () => {
  it("finds the Business units and Roles pages under Settings", () => {
    expect(settingsPage("nav-settings-business-units")).toMatchObject({
      item: { to: "/settings/business-units", access: { org: "business_units.manage" } },
      meta: { titleKey: "nav.settingsBusinessUnits", groupKey: "nav.settings" },
    });
    expect(settingsPage("nav-settings-roles").item.access).toEqual({ org: "roles.read" });
  });

  it("fails for an unknown item", () => {
    expect(() => settingsPage("nav-settings-unknown")).toThrow("No settings nav item");
  });
});
