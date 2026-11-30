/**
 * The E2E accounts. `global-setup.ts` creates one organization per Playwright project with the
 * API's `bootstrap` command, so projects that run in parallel never share login throttling
 * counters (spec §7.3): one project's wrong-password scenario cannot lock another project out.
 *
 * The password exists only in the dedicated E2E test database.
 */
export const E2E_PASSWORD = "e2e-owner-password-0001";

export type E2eAccount = {
  organizationSlug: string;
  organizationName: string;
  email: string;
  displayName: string;
  password: string;
};

/** The account of a project such as `pt-BR-dark`: organization `e2e-pt-br-dark`. */
export function accountFor(projectName: string): E2eAccount {
  const slug = `e2e-${projectName.toLowerCase().replace(/[^a-z0-9]+/g, "-")}`;
  return {
    organizationSlug: slug,
    organizationName: `Acme Hiring ${projectName}`,
    email: `owner@${slug}.example.com`,
    displayName: "Ada Lovelace",
    password: E2E_PASSWORD,
  };
}
