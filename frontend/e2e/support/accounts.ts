/**
 * The E2E accounts. `global-setup.ts` creates one organization per Playwright project with the
 * API's `bootstrap` command, so projects that run in parallel never share login throttling
 * counters (spec §7.3): one project's wrong-password scenario cannot lock another project out.
 *
 * The password exists only in the dedicated E2E test database. A remote run (`target.ts`) signs in
 * to an existing account instead, whose names it reads from the API.
 */
export const E2E_PASSWORD = "e2e-owner-password-0001";

export type E2eAccount = {
  organizationSlug: string;
  /** `null` when only the API knows it (a remote target). */
  organizationName: string | null;
  email: string;
  /** `null` when only the API knows it (a remote target). */
  displayName: string | null;
  password: string;
};

/** An account the E2E run creates itself, so every value is known. */
export type BootstrapAccount = E2eAccount & { organizationName: string; displayName: string };

/** The account of a project such as `pt-BR-dark`: organization `e2e-pt-br-dark`. */
export function accountFor(projectName: string): BootstrapAccount {
  const slug = `e2e-${projectName.toLowerCase().replace(/[^a-z0-9]+/g, "-")}`;
  return {
    organizationSlug: slug,
    organizationName: `Acme Hiring ${projectName}`,
    email: `owner@${slug}.example.com`,
    displayName: "Ada Lovelace",
    password: E2E_PASSWORD,
  };
}

/**
 * The owner of a second organization of the same project (`e2e-pt-br-dark-other`), for the
 * isolation scenarios between organizations (spec §11 S7 AC 5).
 */
export function otherAccountFor(projectName: string): BootstrapAccount {
  const account = accountFor(projectName);
  const slug = `${account.organizationSlug}-other`;
  return {
    organizationSlug: slug,
    organizationName: `Globex Talent ${projectName}`,
    email: `owner@${slug}.example.com`,
    displayName: "Grace Hopper",
    password: E2E_PASSWORD,
  };
}
