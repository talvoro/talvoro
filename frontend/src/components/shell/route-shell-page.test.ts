import { describe, expect, it } from "vitest";

import { type ShellPageSlug, shellPage } from "./route-shell-page";

const SLUGS: readonly ShellPageSlug[] = [
  "jobs",
  "candidates",
  "pipeline",
  "interviews",
  "inbox",
  "documents",
  "settings.team",
  "settings.roles",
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
    expect(shellPage("settings.roles").meta.groupKey).toBe("nav.settings");
    expect(shellPage("settings.team").item.to).toBe("/settings/team");
  });
});
