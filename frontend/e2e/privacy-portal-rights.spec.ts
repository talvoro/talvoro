/**
 * The candidate privacy portal's rights pages: the AI evaluations and requests on the portal home,
 * the data export, human review requests with their answer, and erasure (consent, privacy, and AI
 * audit spec §7.5, §7.6, §9 S8), against the real API through the one-origin static server. Every
 * sign-in goes through the magic link emailed to the local Mailpit (`support/mailpit.ts`). Each
 * scenario creates its own candidates through the staff API, never the database, and sends its
 * link requests from a client address of its own. Runs in every project: `en-US` and `pt-BR`,
 * Light and Dark.
 */

import type { Route } from "@playwright/test";

import { expect, test } from "./support/app-test";
import { animationsFinished, findContrastFailures } from "./support/audits";
import { useOwnClientAddress } from "./support/client-address";
import { emailedPortalLink, messageCount, waitForMessages } from "./support/mailpit";
import {
  answerTo,
  apiUrl,
  type PortalMe,
  portalDate,
  requestPortalLinkOnPage,
  screenshot,
  signInInOtherTab,
  signInToPortal,
} from "./support/portal";
import { OwnerApi } from "./support/team-api";
import { randomUUID } from "node:crypto";
import { readFile } from "node:fs/promises";

type CandidateExport = {
  format: string;
  version: number;
  candidate: { full_name: string; email: string };
  consents: { purpose: string; action: string; notice: { version: number; sha256: string } }[];
};
type RequestEntry = { id: string; kind: string; status: string; due_at: string };
type ErasureBody = { request_id: string; status: string; erased_at?: string | null; execute_after?: string | null };

/** A promise the test resolves itself: `opened` settles once `open` is called. */
function latch(): { opened: Promise<void>; open: () => void } {
  let open: () => void = () => undefined;
  const opened = new Promise<void>((resolve) => {
    open = resolve;
  });
  return { opened, open };
}

const RECENT_SIGN_IN_REQUIRED = {
  type: "urn:talvoro:problem:recent-sign-in-required",
  title: "Recent Sign-In Required",
  status: 403,
  detail: "Erasure needs a portal sign-in from the last 15 minutes.",
};

test.describe("Privacy portal rights", () => {
  test("a candidate downloads their data, asks for a human review, and reads the answer", async ({
    app,
    page,
    account,
  }) => {
    test.setTimeout(240_000);
    await useOwnClientAddress(page);
    const meUrl = apiUrl(app, "v1/portal/me");
    const consentUrl = apiUrl(app, "v1/portal/consents/ai_scoring");
    const exportUrl = apiUrl(app, "v1/portal/export");
    const requestsUrl = apiUrl(app, "v1/portal/requests");
    const baseRequests = [meUrl, apiUrl(app, "v1/portal/links"), apiUrl(app, "v1/portal/sessions")];
    const { unitId, email, fullName, me } = await signInToPortal(app, account);

    // AC 1: the portal home lists the AI evaluations and the requests, both empty for a new
    // candidate, and offers the three rights.
    await expect(page.getByTestId("privacy-evaluations-empty")).toHaveText(app.t("privacy.evaluations.empty"));
    await expect(page.getByTestId("privacy-requests-empty")).toHaveText(app.t("privacy.requests.empty"));
    await expect(page.getByTestId("privacy-export-download")).toHaveText(app.t("privacy.rights.export.download"));
    await expect(page.getByTestId("privacy-review-new")).toHaveText(app.t("privacy.rights.review.action"));
    await expect(page.getByTestId("privacy-erase-open")).toHaveText(app.t("privacy.rights.erasure.action"));

    // A grant first, so the export has a consent to show.
    expect(await answerTo(page, "PUT", consentUrl, () => page.getByTestId("consent-grant-ai_scoring").click())).toBe(
      200,
    );
    await expect(page.getByTestId("consent-status-ai_scoring")).toHaveText(app.t("privacy.consents.status.active"));
    await app.expectGlobalCriteria("privacy.home.title", { apiRequests: [...baseRequests, consentUrl] });
    await screenshot(page, "privacy-rights-home");

    // AC 3: "Download my data" downloads the export, with the candidate and their consents.
    const download = page.waitForEvent("download");
    const reloaded = page.waitForResponse((response) => response.url() === meUrl && response.status() === 200);
    expect(await answerTo(page, "GET", exportUrl, () => page.getByTestId("privacy-export-download").click())).toBe(200);
    const file = await download;
    expect(file.suggestedFilename()).toBe("talvoro-candidate-export.json");
    const exported = JSON.parse(await readFile((await file.path()) ?? "", "utf8")) as CandidateExport;
    expect(exported).toMatchObject({ format: "talvoro.candidate-export", version: 1 });
    expect(exported.candidate).toMatchObject({ full_name: fullName, email });
    expect(exported.consents).toEqual([
      expect.objectContaining({
        purpose: "ai_scoring",
        action: "granted",
        notice: expect.objectContaining({
          version: me.notices.ai_scoring.version,
          sha256: me.notices.ai_scoring.sha256,
        }),
      }),
    ]);
    await expect(page.getByTestId("privacy-export-done")).toHaveText(
      app.t("privacy.rights.export.done", { file: "talvoro-candidate-export.json" }),
    );
    // The export is recorded as a completed request, listed on the home page.
    await reloaded;
    const exportRow = page.locator('[data-testid^="privacy-request-"][data-kind="export"]');
    await expect(exportRow).toHaveAttribute("data-status", "completed");
    await expect(exportRow.getByRole("link")).toHaveText(app.t("candidates.requests.kinds.export"));
    await app.expectGlobalCriteria("privacy.home.title", { apiRequests: [...baseRequests, consentUrl, exportUrl] });

    // AC 1 and AC 3: a human review request, about no evaluation in particular (none is recorded).
    await page.getByTestId("privacy-review-new").click();
    const form = page.getByTestId("privacy-review-form");
    await expect(page.getByTestId("privacy-review").getByRole("heading", { level: 1 })).toHaveText(
      app.t("privacy.review.title"),
    );
    await expect(page.getByTestId("field-review-kind")).toHaveText(app.t("candidates.requests.kinds.human_review"));
    await expect(page.getByTestId("field-review-evaluation")).toHaveCount(0);
    await expect(page.getByTestId("privacy-review-no-evaluations")).toHaveText(app.t("privacy.review.noEvaluations"));
    // A message is required.
    await page.getByTestId("privacy-review-submit").click();
    await expect(page.getByTestId("field-review-message-error")).toHaveText(
      app.t("privacy.review.validation.messageRequired"),
    );
    await app.expectGlobalCriteria("privacy.review.title", { apiRequests: [...baseRequests, consentUrl, exportUrl] });
    await screenshot(page, "privacy-review-form");

    const message = `Please have a person look at my application ${randomUUID().slice(0, 8)}.`;
    await form.getByTestId("field-review-message").fill(message);
    const created = page.waitForResponse((response) => response.url() === requestsUrl);
    const sent = page.waitForRequest((request) => request.url() === requestsUrl);
    await page.getByTestId("privacy-review-submit").click();
    expect((await sent).postDataJSON()).toEqual({ kind: "human_review", message, ai_audit_entry_id: null });
    const createdResponse = await created;
    expect(createdResponse.status()).toBe(201);
    const request = (await createdResponse.json()) as RequestEntry;
    expect(request).toMatchObject({ kind: "human_review", status: "open" });

    // The request's page: open, with the message, and no answer yet.
    const requestUrl = apiUrl(app, `v1/portal/requests/${request.id}`);
    const detail = page.getByTestId("privacy-request-detail");
    await expect(detail).toHaveAttribute("data-status", "open");
    await expect(page).toHaveURL(
      new URL(
        `/privacy/${account.organizationSlug}/requests/${request.id}?sent=true`,
        app.monitor.appOrigin,
      ).toString(),
    );
    await expect(page.getByTestId("privacy-request-sent")).toContainText(app.t("privacy.requestPage.sentTitle"));
    await expect(detail.getByRole("heading", { level: 1 })).toHaveText(app.t("candidates.requests.kinds.human_review"));
    await expect(page.getByTestId("privacy-request-detail-status-badge")).toHaveText(
      app.t("candidates.requests.statuses.open"),
    );
    await expect(page.getByTestId("privacy-request-detail-due")).toHaveText(portalDate(app.locale, request.due_at));
    await expect(page.getByTestId("privacy-request-detail-message")).toHaveText(message);
    await expect(page.getByTestId("privacy-request-detail-no-answer")).toBeVisible();
    await expect(page.getByTestId("privacy-request-detail-response")).toHaveCount(0);
    // The API emails the candidate a confirmation (the third email, after the notice and the link).
    await waitForMessages(email, 3);
    // The page reads the request again when it opens, since an answer can arrive at any time.
    await app.expectGlobalCriteria("privacy.requestPage.title", {
      apiRequests: [...baseRequests, consentUrl, exportUrl, requestsUrl, requestUrl],
    });
    await screenshot(page, "privacy-review-open");

    // AC 1: back home, the request is listed as open with its due date.
    await page.getByTestId("privacy-request-back").click();
    const row = page.getByTestId(`privacy-request-${request.id}`);
    await expect(row).toHaveAttribute("data-status", "open");
    await expect(page.getByTestId(`privacy-request-status-${request.id}`)).toHaveText(
      app.t("candidates.requests.statuses.open"),
    );
    await expect(page.getByTestId(`privacy-request-due-${request.id}`)).toHaveText(
      portalDate(app.locale, request.due_at),
    );
    await expect(page.getByTestId(`privacy-request-answered-${request.id}`)).toHaveCount(0);

    // A person at the organization answers through the staff API; the answer is read in the portal.
    const answer = `We reviewed your application by hand ${randomUUID().slice(0, 8)}.`;
    const owner = await OwnerApi.signIn(app.monitor.appOrigin, account);
    await owner.resolveReview(unitId, request.id, { resolution: "confirmed", response: answer });
    await owner.dispose();
    expect(
      await answerTo(page, "GET", requestUrl, () => page.getByTestId(`privacy-request-link-${request.id}`).click()),
    ).toBe(200);
    await expect(detail).toHaveAttribute("data-status", "completed");
    await expect(page.getByTestId("privacy-request-detail-resolution")).toHaveAttribute("data-resolution", "confirmed");
    await expect(page.getByTestId("privacy-request-detail-resolution")).toContainText(
      app.t("candidates.requests.resolutions.confirmed"),
    );
    await expect(page.getByTestId("privacy-request-detail-response")).toHaveText(answer);
    await expect(page.getByTestId("privacy-request-detail-no-answer")).toHaveCount(0);
    await app.expectGlobalCriteria("privacy.requestPage.title", {
      apiRequests: [...baseRequests, consentUrl, exportUrl, requestsUrl, requestUrl],
    });
    await screenshot(page, "privacy-review-answered");
  });

  test("a candidate erases their data and keeps the receipt; the session ends and a new link sends nothing", async ({
    app,
    page,
    account,
  }) => {
    test.setTimeout(240_000);
    await useOwnClientAddress(page);
    const meUrl = apiUrl(app, "v1/portal/me");
    const linksUrl = apiUrl(app, "v1/portal/links");
    const erasureUrl = apiUrl(app, "v1/portal/erasure");
    const baseRequests = [meUrl, linksUrl, apiUrl(app, "v1/portal/sessions")];
    const { email, me } = await signInToPortal(app, account);
    expect(me.profile.legal_hold_until ?? null, "no legal hold for this candidate").toBeNull();

    // AC 2: the erasure page explains what is removed and what is kept, before anything happens.
    await page.getByTestId("privacy-erase-open").click();
    const erase = page.getByTestId("privacy-erase");
    await expect(erase.getByRole("heading", { level: 1 })).toHaveText(app.t("privacy.erase.title"));
    await expect(erase).toHaveAttribute("data-hold", "none");
    for (const item of ["record", "messages", "evaluations", "files", "sessions"]) {
      await expect(page.getByTestId(`privacy-erase-removed-${item}`)).toHaveText(
        app.t(`privacy.erase.removed.${item}`),
      );
    }
    for (const item of ["counts", "consents", "requests", "audit"]) {
      await expect(page.getByTestId(`privacy-erase-kept-${item}`)).toHaveText(app.t(`privacy.erase.kept.${item}`));
    }
    await expect(page.getByTestId("privacy-erase-recent-sign-in-rule")).toHaveText(
      app.t("privacy.erase.recentSignInRule"),
    );
    // No destructive action shows before the confirmation step.
    await expect(page.getByTestId("privacy-erase-confirm")).toHaveCount(0);
    await app.expectGlobalCriteria("privacy.erase.title", { apiRequests: baseRequests });
    await screenshot(page, "privacy-erase");

    // AC 2: the confirmation step. Keeping the data closes it and erases nothing.
    await page.getByTestId("privacy-erase-start").click();
    const dialog = page.getByTestId("privacy-erase-dialog");
    await expect(dialog.getByRole("heading")).toHaveText(app.t("privacy.erase.confirmTitle"));
    await expect(dialog).toContainText(app.t("privacy.erase.confirmNow"));
    await app.expectGlobalCriteria("privacy.erase.title", { apiRequests: baseRequests });
    await screenshot(page, "privacy-erase-confirm");
    await page.getByTestId("privacy-erase-confirm").hover();
    await animationsFinished(page);
    expect(await findContrastFailures(page), "erasure confirmation hover contrast (REL-07)").toEqual([]);
    await screenshot(page, "privacy-erase-confirm-hover");
    await page.getByTestId("privacy-erase-cancel").click();
    await expect(dialog).toHaveCount(0);
    expect(app.monitor.apiRequests()).not.toContain(erasureUrl);

    // AC 3: erase, and see the receipt.
    await page.getByTestId("privacy-erase-start").click();
    const sent = page.waitForRequest((request) => request.url() === erasureUrl);
    const answered = page.waitForResponse((response) => response.url() === erasureUrl);
    await page.getByTestId("privacy-erase-confirm").click();
    expect((await sent).postDataJSON()).toEqual({ confirm: true });
    const erasureResponse = await answered;
    expect(erasureResponse.status()).toBe(200);
    const erased = (await erasureResponse.json()) as ErasureBody;
    expect(erased.status).toBe("completed");
    const receipt = page.getByTestId("privacy-erasure-receipt");
    await expect(receipt).toHaveAttribute("data-status", "completed");
    await expect(receipt.getByRole("heading", { level: 1 })).toHaveText(app.t("privacy.erase.receiptTitle"));
    await expect(page.getByTestId("privacy-erasure-receipt-id")).toHaveText(erased.request_id);
    await expect(page.getByTestId("privacy-erasure-receipt-erased-at")).toBeVisible();
    await expect(page.getByTestId("privacy-erasure-receipt-organization")).toHaveText(me.controller.organization_name);
    await app.expectGlobalCriteria("privacy.erase.title", { apiRequests: [...baseRequests, erasureUrl] });
    await screenshot(page, "privacy-erasure-receipt");

    // AC 3: the old session gets `401`, and the portal shows the request form again.
    const stale = await page.request.get(meUrl);
    expect(stale.status()).toBe(401);
    expect(await answerTo(page, "GET", meUrl, () => page.getByTestId("privacy-erasure-receipt-back").click())).toBe(
      401,
    );
    await expect(page.getByTestId("privacy-request-form")).toBeVisible();
    await expect(page.getByTestId("privacy-portal")).toHaveCount(0);

    // AC 3: a new link request for the erased email gets the same confirmation and sends no email.
    const before = await messageCount(email);
    const response = await requestPortalLinkOnPage(app, email);
    const traceId = await response.headerValue("x-request-id");
    expect(traceId).toBeTruthy();
    // The 202 precedes the account lookup. Wait for this request's background outcome before
    // checking Mailpit. The API logs not_sent once the lookup has found no links to send.
    const apiLog = new URL("../test-results/community-api.log", import.meta.url);
    await expect
      .poll(
        async () => {
          const log = await readFile(apiLog, "utf8");
          const outcome = log
            .split("\n")
            .find((line) => line.includes('event="portal.link.requested"') && line.includes(`trace_id="${traceId}"`));
          return outcome?.match(/outcome="([^"]+)"/)?.[1];
        },
        { message: "background outcome of the erased candidate's link request", timeout: 20_000 },
      )
      .toBe("not_sent");
    expect(await messageCount(email), "emails to the erased candidate after the erasure").toBe(before);
    await app.expectGlobalCriteria("privacy.home.title", { apiRequests: [...baseRequests, erasureUrl] });
  });

  test("a US candidate's erasure is scheduled for the end of the legal hold, with its date", async ({
    app,
    page,
    account,
  }) => {
    test.setTimeout(180_000);
    await useOwnClientAddress(page);
    const meUrl = apiUrl(app, "v1/portal/me");
    const erasureUrl = apiUrl(app, "v1/portal/erasure");
    const baseRequests = [meUrl, apiUrl(app, "v1/portal/links"), apiUrl(app, "v1/portal/sessions")];
    // A US resident: the one-year legal hold schedules the erasure instead of running it.
    const { me } = await signInToPortal(app, account, { countryCode: "US" });
    const holdUntil = me.profile.legal_hold_until ?? "";
    expect(holdUntil, "a legal hold for a US candidate").not.toBe("");

    // AC 2: the page says the erasure will be scheduled, and until when.
    await page.getByTestId("privacy-erase-open").click();
    await expect(page.getByTestId("privacy-erase")).toHaveAttribute("data-hold", "legal-hold");
    await expect(page.getByTestId("privacy-erase-hold")).toContainText(app.t("privacy.erase.holdTitle"));
    await expect(page.getByTestId("privacy-erase-hold-until")).toHaveText(portalDate(app.locale, holdUntil));
    await page.getByTestId("privacy-erase-start").click();
    await expect(page.getByTestId("privacy-erase-dialog")).toContainText(app.t("privacy.erase.confirmScheduled"));
    await app.expectGlobalCriteria("privacy.erase.title", { apiRequests: baseRequests });
    await screenshot(page, "privacy-erase-hold-confirm");

    const answered = page.waitForResponse((response) => response.url() === erasureUrl);
    await page.getByTestId("privacy-erase-confirm").click();
    const erasureResponse = await answered;
    expect(erasureResponse.status()).toBe(200);
    const scheduled = (await erasureResponse.json()) as ErasureBody;
    expect(scheduled.status).toBe("scheduled");
    const executeAfter = scheduled.execute_after ?? "";
    expect(executeAfter).not.toBe("");

    // AC 3: the scheduled date, and the request in the list.
    const view = page.getByTestId("privacy-erasure-scheduled");
    await expect(view.getByRole("heading", { level: 1 })).toHaveText(app.t("privacy.erase.scheduledTitle"));
    await expect(page.getByTestId("privacy-erasure-scheduled-date")).toHaveText(portalDate(app.locale, executeAfter));
    await expect(page.getByTestId("privacy-erasure-scheduled-id")).toHaveText(scheduled.request_id);
    await app.expectGlobalCriteria("privacy.erase.title", { apiRequests: [...baseRequests, erasureUrl] });
    await screenshot(page, "privacy-erasure-scheduled");

    // The session stays open under the hold: the home lists the scheduled erasure, and every
    // consent was withdrawn.
    await page.getByTestId("privacy-erase-back").click();
    const row = page.getByTestId(`privacy-request-${scheduled.request_id}`);
    await expect(row).toHaveAttribute("data-kind", "erasure");
    await expect(page.getByTestId(`privacy-request-status-${scheduled.request_id}`)).toHaveText(
      app.t("candidates.requests.statuses.scheduled"),
    );

    // Coming back to the erasure page shows the scheduled date again, read from the request.
    const requestUrl = apiUrl(app, `v1/portal/requests/${scheduled.request_id}`);
    expect(await answerTo(page, "GET", requestUrl, () => page.getByTestId("privacy-erase-open").click())).toBe(200);
    await expect(page.getByTestId("privacy-erasure-scheduled-date")).toHaveText(portalDate(app.locale, executeAfter));
    await expect(page.getByTestId("privacy-erase-start")).toHaveCount(0);
    await app.expectGlobalCriteria("privacy.erase.title", { apiRequests: [...baseRequests, erasureUrl, requestUrl] });
  });

  test("an erasure from a sign-in older than 15 minutes asks for a new link and erases nothing", async ({
    app,
    page,
    account,
  }) => {
    test.setTimeout(180_000);
    await useOwnClientAddress(page);
    const slug = account.organizationSlug;
    const linksUrl = apiUrl(app, "v1/portal/links");
    const erasureUrl = apiUrl(app, "v1/portal/erasure");
    const baseRequests = [apiUrl(app, "v1/portal/me"), linksUrl, apiUrl(app, "v1/portal/sessions")];
    const { email } = await signInToPortal(app, account);

    // The API's answer to an erasure from a session opened more than 15 minutes ago, as documented.
    // A real session cannot age 15 minutes in a test, so the answer is the API's documented body.
    await page.route(erasureUrl, (route) =>
      route.fulfill({
        status: 403,
        contentType: "application/problem+json",
        body: JSON.stringify(RECENT_SIGN_IN_REQUIRED),
      }),
    );
    app.monitor.expectErrorResponse({ url: erasureUrl, status: 403 });
    await page.getByTestId("privacy-erase-open").click();
    await page.getByTestId("privacy-erase-start").click();
    expect(await answerTo(page, "POST", erasureUrl, () => page.getByTestId("privacy-erase-confirm").click())).toBe(403);

    // AC 2: the page asks for a new link; the confirmation step is gone, and nothing was erased.
    await expect(page.getByTestId("privacy-erase-dialog")).toHaveCount(0);
    await expect(page.getByTestId("privacy-erase-recent-sign-in")).toContainText(
      app.t("privacy.erase.recentSignInTitle"),
    );
    await expect(page.getByTestId("privacy-erase-start")).toHaveCount(0);
    await expect(page.getByTestId("privacy-erasure-receipt")).toHaveCount(0);
    await app.expectGlobalCriteria("privacy.erase.title", { apiRequests: [...baseRequests, erasureUrl] });
    await screenshot(page, "privacy-erase-recent-sign-in");

    const linkRequest = page.waitForRequest((request) => request.url() === linksUrl);
    expect(await answerTo(page, "POST", linksUrl, () => page.getByTestId("privacy-erase-new-link").click())).toBe(202);
    expect((await linkRequest).postDataJSON()).toEqual({ organization_slug: slug, email });
    await expect(page.getByTestId("privacy-erase-link-sent")).toContainText(app.t("privacy.erase.linkSentDescription"));
    // The new link arrives: the third email, after the notice and the first link.
    await emailedPortalLink(email, slug, 3);
    await app.expectGlobalCriteria("privacy.erase.title", { apiRequests: [...baseRequests, erasureUrl] });
  });

  test("an AI evaluation on the portal home links to a human review request about it", async ({
    app,
    page,
    account,
  }) => {
    test.setTimeout(180_000);
    await useOwnClientAddress(page);
    const meUrl = apiUrl(app, "v1/portal/me");
    const baseRequests = [meUrl, apiUrl(app, "v1/portal/links"), apiUrl(app, "v1/portal/sessions")];
    await signInToPortal(app, account);

    // No staff route runs an AI evaluation yet, so the overview the API answers gets one entry added
    // on its way to the page, in the documented shape.
    const evaluation: PortalMe["ai_evaluations"][number] = {
      id: randomUUID(),
      occurred_at: "2026-11-30T14:03:00Z",
      purpose: "ai_scoring",
      feature: "candidate_match",
      provider: "fake",
      model: "fake-model-1",
    };
    await page.route(meUrl, async (route) => {
      const response = await route.fetch();
      const body = (await response.json()) as PortalMe;
      await route.fulfill({ response, json: { ...body, ai_evaluations: [evaluation] } });
    });
    expect(await answerTo(page, "GET", meUrl, () => page.reload())).toBe(200);

    // AC 1: the evaluation is listed, with its purpose, date, and model.
    const item = page.getByTestId(`privacy-evaluation-${evaluation.id}`);
    await expect(item).toBeVisible();
    await expect(page.getByTestId(`privacy-evaluation-purpose-${evaluation.id}`)).toHaveText(
      app.t("privacy.purposes.ai_scoring.title"),
    );
    await expect(page.getByTestId(`privacy-evaluation-model-${evaluation.id}`)).toHaveText(
      "candidate_match · fake · fake-model-1",
    );
    await expect(page.getByTestId("privacy-evaluations-empty")).toHaveCount(0);
    await app.expectGlobalCriteria("privacy.home.title", { apiRequests: baseRequests });
    await screenshot(page, "privacy-evaluations");

    // AC 1: its review link opens the form with the evaluation chosen.
    await page.getByTestId(`privacy-evaluation-review-${evaluation.id}`).click();
    await expect(page.getByTestId("privacy-review-form")).toBeVisible();
    await expect(page.getByTestId("field-review-kind")).toHaveText(app.t("candidates.requests.kinds.human_review"));
    await expect(page.getByTestId("field-review-evaluation")).toContainText(app.t("privacy.purposes.ai_scoring.title"));
    // A dispute names no evaluation: the evaluation field goes away.
    await page.getByTestId("field-review-kind").click();
    await page.getByTestId("review-kind-option-dispute").click();
    await expect(page.getByTestId("field-review-kind")).toHaveText(app.t("candidates.requests.kinds.dispute"));
    await expect(page.getByTestId("field-review-evaluation")).toHaveCount(0);
    await app.expectGlobalCriteria("privacy.review.title", { apiRequests: baseRequests });
  });

  test("a changed session dismisses an open erasure confirmation", async ({ app, page, account }) => {
    test.setTimeout(180_000);
    await useOwnClientAddress(page);
    const candidate = await signInToPortal(app, account);

    await page.getByTestId("privacy-erase-open").click();
    await page.getByTestId("privacy-erase-start").click();
    await expect(page.getByTestId("privacy-erase-confirm-name")).toContainText(candidate.fullName);
    await expect(page.getByTestId("privacy-erase-confirm-email")).toContainText(candidate.email);
    await expect(page.getByTestId("privacy-erase-confirm-organization")).toContainText(
      candidate.me.controller.organization_name,
    );
    await expect(page.getByTestId("privacy-erase-confirm-business-unit")).toContainText(
      candidate.me.controller.business_unit_name,
    );

    const other = await signInInOtherTab(app, account, "second");
    await expect(page.getByTestId("privacy-erase-dialog")).toHaveCount(0);
    await expect(page.getByTestId("privacy-erase-session-changed")).toContainText(
      app.t("privacy.erase.sessionChanged"),
    );
    await app.expectGlobalCriteria("privacy.erase.title", {
      apiRequests: [apiUrl(app, "v1/portal/me"), apiUrl(app, "v1/portal/links"), apiUrl(app, "v1/portal/sessions")],
    });
    await screenshot(page, "privacy-candidate-changed");
    await page.getByTestId("privacy-erase-back").click();
    await expect(page.getByTestId("privacy-candidate-email")).toHaveText(other.email);
    await other.tab.close();
  });

  test("an erase page for a different organization offers the correct sign-in", async ({ app, page, account }) => {
    test.setTimeout(180_000);
    await useOwnClientAddress(page);
    await signInToPortal(app, account);
    const otherSlug = `other-${account.organizationSlug}`;
    await page.goto(`/privacy/${otherSlug}/erase`);
    await expect(page.getByTestId("privacy-organization-mismatch")).toHaveText(
      app.t("privacy.request.organizationMismatch"),
    );
    await expect(page.getByTestId("privacy-erase-start")).toHaveCount(0);

    const linkUrl = apiUrl(app, "v1/portal/links");
    const requested = page.waitForRequest((request) => request.url() === linkUrl && request.method() === "POST");
    await requestPortalLinkOnPage(app, "candidate@example.test");
    expect((await requested).postDataJSON()).toEqual({ organization_slug: otherSlug, email: "candidate@example.test" });
    await app.expectGlobalCriteria("privacy.erase.title", {
      apiRequests: [apiUrl(app, "v1/portal/me"), linkUrl, apiUrl(app, "v1/portal/sessions")],
    });
  });

  test("a response from an earlier erasure confirmation cannot make a claim about the current session", async ({
    app,
    page,
    account,
  }) => {
    test.setTimeout(180_000);
    await useOwnClientAddress(page);
    await signInToPortal(app, account);
    const erasureUrl = apiUrl(app, "v1/portal/erasure");
    const responseHeld = latch();
    const releaseAnswer = latch();
    await page.route(erasureUrl, async (route) => {
      responseHeld.open();
      await releaseAnswer.opened;
      // Simulate a definitive refusal to the first confirmation without sending a mutation to the API.
      await route.fulfill({ status: 403, contentType: "application/problem+json", json: RECENT_SIGN_IN_REQUIRED });
    });
    app.monitor.expectErrorResponse({ url: erasureUrl, status: 403 });
    await page.getByTestId("privacy-erase-open").click();
    await page.getByTestId("privacy-erase-start").click();
    await page.getByTestId("privacy-erase-confirm").click();
    await responseHeld.opened;
    const other = await signInInOtherTab(app, account, "while-confirming");
    const changed = page.getByTestId("privacy-erase-session-changed");
    await expect(changed).toBeVisible();
    expect(await answerTo(page, "POST", erasureUrl, async () => releaseAnswer.open())).toBe(403);
    await expect(changed).toContainText(app.t("privacy.erase.sessionChanged"));
    await expect(page.getByText(app.t("privacy.erase.failed"))).toHaveCount(0);
    await expect(page.getByTestId("privacy-erasure-receipt")).toHaveCount(0);
    await app.expectGlobalCriteria("privacy.erase.title", {
      apiRequests: [
        apiUrl(app, "v1/portal/me"),
        apiUrl(app, "v1/portal/links"),
        apiUrl(app, "v1/portal/sessions"),
        erasureUrl,
      ],
    });
    await other.tab.close();
  });

  test("a signed-in candidate can request review and erasure, across reloads, when portal storage refuses writes", async ({
    app,
    page,
    account,
  }) => {
    test.setTimeout(180_000);
    await useOwnClientAddress(page);
    await page.addInitScript(() => {
      const recordKey = "talvoro.portal.session";
      Storage.prototype.setItem.call(
        localStorage,
        recordKey,
        JSON.stringify({
          organizationSlug: "previous-organization",
          organizationName: "Previous Organization",
          businessUnitName: "Previous Unit",
        }),
      );
      const setItem = Storage.prototype.setItem;
      Storage.prototype.setItem = function (key: string, value: string) {
        // Every portal write is refused, so nothing the sign-in wrote to storage survives a reload.
        if (this === localStorage && key.startsWith("talvoro.portal.")) {
          throw new DOMException("Storage quota exceeded", "QuotaExceededError");
        }
        setItem.call(this, key, value);
      };
    });
    const { email } = await signInToPortal(app, account);

    // A reload loses this tab's memory; the session's organization must still be known.
    await page.getByTestId("privacy-review-new").click();
    await page.reload();
    await expect(page.getByTestId("privacy-review-form")).toBeVisible();
    await expect(page.getByTestId("privacy-review-submit")).toBeEnabled();
    const message = "Please have a person review my application.";
    await page.getByTestId("field-review-message").fill(message);
    const requestsUrl = apiUrl(app, "v1/portal/requests");
    const created = page.waitForResponse(
      (response) => response.url() === requestsUrl && response.request().method() === "POST",
    );
    await page.getByTestId("privacy-review-submit").click();
    const response = await created;
    expect(response.status()).toBe(201);
    const request = (await response.json()) as RequestEntry;
    await expect(page.getByTestId("privacy-request-detail-message")).toHaveText(message);
    await page.getByTestId("privacy-request-back").click();

    await page.getByTestId("privacy-erase-open").click();
    await page.reload();
    await page.getByTestId("privacy-erase-start").click();
    await expect(page.getByTestId("privacy-erase-confirm-email")).toHaveText(email);
    const erasureUrl = apiUrl(app, "v1/portal/erasure");
    expect(await answerTo(page, "POST", erasureUrl, () => page.getByTestId("privacy-erase-confirm").click())).toBe(200);
    await expect(page.getByTestId("privacy-erasure-receipt")).toHaveAttribute("data-status", "completed");
    await app.expectGlobalCriteria("privacy.erase.title", {
      apiRequests: [
        apiUrl(app, "v1/portal/me"),
        apiUrl(app, "v1/portal/links"),
        apiUrl(app, "v1/portal/sessions"),
        requestsUrl,
        erasureUrl,
        `${requestsUrl}/${request.id}`,
      ],
    });
  });

  test("a review with a lost response asks the candidate to check the overview before retrying", async ({
    app,
    page,
    account,
  }) => {
    test.setTimeout(180_000);
    await useOwnClientAddress(page);
    await signInToPortal(app, account);
    const requestsUrl = apiUrl(app, "v1/portal/requests");
    const message = "Please review how my application was handled.";
    await page.getByTestId("privacy-review-new").click();
    const field = page.getByTestId("field-review-message");
    await field.fill(message);

    // The API creates the review, but its response never reaches the browser.
    app.monitor.expectFailedRequest(requestsUrl);
    await page.route(requestsUrl, async (route) => {
      const response = await route.fetch();
      expect(response.status()).toBe(201);
      await route.abort("connectionclosed");
    });
    const lost = page.waitForEvent("requestfailed", (request) => request.url() === requestsUrl);
    const submit = page.getByTestId("privacy-review-submit");
    await submit.click();
    await lost;

    const notice = page.getByTestId("privacy-review-error");
    await expect(notice).toContainText(app.t("privacy.review.unconfirmed"));
    await expect(notice).not.toContainText(app.t("privacy.review.failed"));
    await expect(field).toHaveValue(message);
    await expect(submit).toBeEnabled();
    await app.expectGlobalCriteria("privacy.review.title", {
      apiRequests: [
        apiUrl(app, "v1/portal/me"),
        apiUrl(app, "v1/portal/links"),
        apiUrl(app, "v1/portal/sessions"),
        requestsUrl,
      ],
    });
    await screenshot(page, "privacy-review-unconfirmed");

    await page.getByTestId("privacy-review-unconfirmed-check").click();
    const openRows = page.getByTestId("privacy-requests").getByRole("row").and(page.locator('[data-status="open"]'));
    await expect(openRows).toHaveCount(1);
  });

  test("a review draft is cleared when the session changes", async ({ app, page, account }) => {
    test.setTimeout(180_000);
    await useOwnClientAddress(page);
    await signInToPortal(app, account);
    await page.getByTestId("privacy-review-new").click();
    await page.getByTestId("field-review-message").fill("Private review draft for the first candidate.");
    const other = await signInInOtherTab(app, account, "review");
    await expect(page.getByTestId("privacy-review-session-changed")).toContainText(
      app.t("privacy.review.sessionChanged"),
    );
    await expect(page.getByTestId("field-review-message")).toHaveCount(0);
    await expect(page.getByTestId("privacy-review-submit")).toBeDisabled();
    await page.keyboard.press("Enter");
    expect(app.monitor.apiRequests()).not.toContain(apiUrl(app, "v1/portal/requests"));
    await app.expectGlobalCriteria("privacy.review.title", {
      apiRequests: [apiUrl(app, "v1/portal/me"), apiUrl(app, "v1/portal/links"), apiUrl(app, "v1/portal/sessions")],
    });
    await other.tab.close();
  });

  test("a request's message and answer are gone once another candidate signs in or the session ends", async ({
    app,
    page,
    account,
  }) => {
    test.setTimeout(300_000);
    await useOwnClientAddress(page);
    const meUrl = apiUrl(app, "v1/portal/me");
    const requestsUrl = apiUrl(app, "v1/portal/requests");
    const signOutUrl = apiUrl(app, "v1/portal/sessions/current");
    const baseRequests = [meUrl, apiUrl(app, "v1/portal/links"), apiUrl(app, "v1/portal/sessions"), requestsUrl];
    const { unitId } = await signInToPortal(app, account);

    // A review request, with its message and, once a person resolved it, the answer.
    await page.getByTestId("privacy-review-new").click();
    const message = `Please check my application ${randomUUID().slice(0, 8)}.`;
    await page.getByTestId("field-review-message").fill(message);
    const created = page.waitForResponse((response) => response.url() === requestsUrl);
    await page.getByTestId("privacy-review-submit").click();
    const request = (await (await created).json()) as RequestEntry;
    const requestUrl = apiUrl(app, `v1/portal/requests/${request.id}`);
    await expect(page.getByTestId("privacy-request-detail-message")).toHaveText(message);
    const answer = `We checked it by hand ${randomUUID().slice(0, 8)}.`;
    const owner = await OwnerApi.signIn(app.monitor.appOrigin, account);
    await owner.resolveReview(unitId, request.id, { resolution: "confirmed", response: answer });
    await owner.dispose();
    await page.getByTestId("privacy-request-back").click();
    expect(
      await answerTo(page, "GET", requestUrl, () => page.getByTestId(`privacy-request-link-${request.id}`).click()),
    ).toBe(200);
    await expect(page.getByTestId("privacy-request-detail-response")).toHaveText(answer);

    // Another candidate signs in from another tab: the request is not theirs (`404`).
    app.monitor.expectErrorResponse({ url: requestUrl, status: 404 });
    const readStarted = latch();
    const releaseRead = latch();
    const holdRead = async (route: Route) => {
      readStarted.open();
      await releaseRead.opened;
      await route.continue();
    };
    await page.route(requestUrl, holdRead);
    const other = await signInInOtherTab(app, account, "other");
    await readStarted.opened;
    await expect(page.getByTestId("privacy-request-loading")).toBeVisible();
    await expect(page.getByText(message)).toHaveCount(0);
    await expect(page.getByText(answer)).toHaveCount(0);
    expect(await answerTo(page, "GET", requestUrl, async () => releaseRead.open())).toBe(404);
    await page.unroute(requestUrl, holdRead);
    await expect(page.getByTestId("page-privacy-request-not-found")).toBeVisible();
    await expect(page.getByTestId("privacy-request-detail-message")).toHaveCount(0);
    await expect(page.getByTestId("privacy-request-detail-response")).toHaveCount(0);
    await expect(page.getByText(message)).toHaveCount(0);
    await expect(page.getByText(answer)).toHaveCount(0);
    await app.expectGlobalCriteria("privacy.requestPage.title", { apiRequests: [...baseRequests, requestUrl] });
    await screenshot(page, "privacy-request-other-candidate");

    // The session ends: the other tab signs out, and no portal session is left (`401`).
    app.monitor.expectErrorResponse({ url: requestUrl, status: 401 });
    await other.tab.getByTestId("privacy-sign-out").click();
    await expect(other.tab.getByTestId("privacy-signed-out")).toBeVisible();
    await expect(page.getByTestId("privacy-request-form")).toBeVisible();
    await expect(page.getByTestId("privacy-request-detail-message")).toHaveCount(0);
    await expect(page.getByTestId("privacy-request-detail-response")).toHaveCount(0);
    await expect(page.getByText(message)).toHaveCount(0);
    await expect(page.getByText(answer)).toHaveCount(0);
    expect(app.monitor.apiRequests()).not.toContain(signOutUrl);
    await app.expectGlobalCriteria("privacy.requestPage.title", { apiRequests: [...baseRequests, requestUrl] });
    await other.tab.close();
  });

  test("an export still on its way when the candidate signs out is never saved", async ({ app, page, account }) => {
    test.setTimeout(180_000);
    await useOwnClientAddress(page);
    const exportUrl = apiUrl(app, "v1/portal/export");
    const signOutUrl = apiUrl(app, "v1/portal/sessions/current");
    const baseRequests = [
      apiUrl(app, "v1/portal/me"),
      apiUrl(app, "v1/portal/links"),
      apiUrl(app, "v1/portal/sessions"),
    ];
    await signInToPortal(app, account);
    const downloads: string[] = [];
    page.on("download", (download) => downloads.push(download.suggestedFilename()));

    // The export's answer is held until the candidate signed out.
    const sent = latch();
    const held = latch();
    await page.route(exportUrl, async (route) => {
      sent.open();
      await held.opened;
      await route.continue();
    });
    await page.getByTestId("privacy-export-download").click();
    await sent.opened;
    await expect(page.getByTestId("privacy-export-download")).toHaveText(app.t("privacy.rights.export.downloading"));

    const cancelled = page.waitForEvent("requestfailed", (request) => request.url() === exportUrl);
    expect(await answerTo(page, "DELETE", signOutUrl, () => page.getByTestId("privacy-sign-out").click())).toBe(204);
    await expect(page.getByTestId("privacy-signed-out")).toHaveText(app.t("privacy.request.signedOut"));
    // The sign-out cancelled the export; its answer, released now, is never saved.
    await cancelled;
    held.open();
    await expect(page.getByTestId("privacy-export-done")).toHaveCount(0);
    expect(downloads, "downloads after the sign-out").toEqual([]);
    await app.expectGlobalCriteria("privacy.home.title", { apiRequests: [...baseRequests, exportUrl, signOutUrl] });
  });

  for (const ending of ["sign-out", "erasure"] as const) {
    test(`a prepared export is discarded when another tab ends the session by ${ending}`, async ({
      app,
      page,
      account,
    }) => {
      test.setTimeout(180_000);
      if (ending === "sign-out") {
        // The browser without BroadcastChannel must still cancel via the storage event.
        await page
          .context()
          .addInitScript(() => Object.defineProperty(window, "BroadcastChannel", { value: undefined }));
      }
      await useOwnClientAddress(page);
      await signInToPortal(app, account);
      const tab = await page.context().newPage();
      await tab.goto(`/privacy/${account.organizationSlug}`);
      await expect(tab.getByTestId("privacy-portal")).toBeVisible();

      const exportUrl = apiUrl(app, "v1/portal/export");
      const ready = latch();
      const release = latch();
      const downloads: string[] = [];
      page.on("download", (download) => downloads.push(download.suggestedFilename()));
      await page.route(exportUrl, async (route) => {
        const response = await route.fetch();
        expect(response.status()).toBe(200);
        ready.open();
        await release.opened;
        await route.fulfill({ response });
      });
      await page.getByTestId("privacy-export-download").click();
      await ready.opened;
      const cancelled = page.waitForEvent("requestfailed", (request) => request.url() === exportUrl);
      if (ending === "sign-out") {
        await tab.getByTestId("privacy-sign-out").click();
        await expect(tab.getByTestId("privacy-signed-out")).toBeVisible();
      } else {
        await tab.getByTestId("privacy-erase-open").click();
        await tab.getByTestId("privacy-erase-start").click();
        await tab.getByTestId("privacy-erase-confirm").click();
        await expect(tab.getByTestId("privacy-erasure-receipt")).toBeVisible();
      }
      await cancelled;
      release.open();
      await expect(page.getByTestId("privacy-request-form")).toBeVisible();
      expect(downloads).toEqual([]);
      await app.expectGlobalCriteria("privacy.home.title", {
        apiRequests: [
          apiUrl(app, "v1/portal/me"),
          apiUrl(app, "v1/portal/links"),
          apiUrl(app, "v1/portal/sessions"),
          exportUrl,
        ],
      });
      await tab.close();
    });
  }

  test("a home refresh that returns 401 removes the previous session's evaluation and requests", async ({
    app,
    page,
    account,
  }) => {
    test.setTimeout(180_000);
    await useOwnClientAddress(page);
    await signInToPortal(app, account);
    const meUrl = apiUrl(app, "v1/portal/me");
    const evaluation: PortalMe["ai_evaluations"][number] = {
      id: randomUUID(),
      occurred_at: "2026-11-30T14:03:00Z",
      purpose: "ai_scoring",
      feature: "candidate_match",
      provider: "fake",
      model: "fake-model-1",
    };
    const request = {
      id: randomUUID(),
      kind: "human_review",
      status: "open",
      due_at: "2026-12-31T00:00:00Z",
      created_at: "2026-11-30T14:03:00Z",
    };
    const withMetadata = async (route: Route) => {
      const response = await route.fetch();
      const body = (await response.json()) as PortalMe;
      await route.fulfill({ response, json: { ...body, ai_evaluations: [evaluation], requests: [request] } });
    };
    await page.route(meUrl, withMetadata);
    await page.reload();
    const evaluationRow = page.getByTestId(`privacy-evaluation-${evaluation.id}`);
    const requestLink = page.getByTestId(`privacy-request-link-${request.id}`);
    await expect(evaluationRow).toBeVisible();
    await expect(requestLink).toBeVisible();
    await page.unroute(meUrl, withMetadata);
    app.monitor.expectErrorResponse({ url: meUrl, status: 401 });
    await page.route(meUrl, (route) =>
      route.fulfill({
        status: 401,
        contentType: "application/problem+json",
        json: { type: "about:blank", title: "Unauthorized", status: 401 },
      }),
    );
    expect(
      await answerTo(page, "GET", meUrl, () =>
        page.evaluate(() => window.dispatchEvent(new Event("visibilitychange"))),
      ),
    ).toBe(401);
    await expect(page.getByTestId("privacy-request-form")).toBeVisible();
    await expect(evaluationRow).toHaveCount(0);
    await expect(requestLink).toHaveCount(0);
    await app.expectGlobalCriteria("privacy.home.title", {
      apiRequests: [meUrl, apiUrl(app, "v1/portal/links"), apiUrl(app, "v1/portal/sessions")],
    });
  });

  test("an erasure whose answer is lost says the result is not confirmed, never that nothing was erased", async ({
    app,
    page,
    account,
  }) => {
    test.setTimeout(180_000);
    await useOwnClientAddress(page);
    const meUrl = apiUrl(app, "v1/portal/me");
    const erasureUrl = apiUrl(app, "v1/portal/erasure");
    const baseRequests = [meUrl, apiUrl(app, "v1/portal/links"), apiUrl(app, "v1/portal/sessions")];
    await signInToPortal(app, account);

    // The erasure reaches the API, which erases the data; its answer never reaches the page.
    app.monitor.expectFailedRequest(erasureUrl);
    await page.route(erasureUrl, async (route) => {
      const response = await route.fetch();
      expect(response.status()).toBe(200);
      await route.abort("connectionclosed");
    });
    await page.getByTestId("privacy-erase-open").click();
    await page.getByTestId("privacy-erase-start").click();
    const lost = page.waitForEvent("requestfailed", (request) => request.url() === erasureUrl);
    await page.getByTestId("privacy-erase-confirm").click();
    await lost;

    const dialogError = page.getByTestId("privacy-erase-dialog-error");
    await expect(dialogError).toHaveAttribute("data-failure", "unconfirmed");
    await expect(dialogError).toHaveText(app.t("privacy.erase.unconfirmedDialog"));
    await expect(page.getByTestId("privacy-erase-unconfirmed")).toContainText(app.t("privacy.erase.unconfirmedTitle"));
    await expect(page.getByTestId("privacy-erase-unconfirmed")).toContainText(
      app.t("privacy.erase.unconfirmedDescription"),
    );
    await expect(page.getByTestId("privacy-erase-error")).toHaveCount(0);
    await expect(page.getByText(app.t("privacy.erase.failed"))).toHaveCount(0);
    // The retry stays.
    await expect(page.getByTestId("privacy-erase-confirm")).toBeEnabled();
    await app.expectGlobalCriteria("privacy.erase.title", { apiRequests: [...baseRequests, erasureUrl] });
    await screenshot(page, "privacy-erase-unconfirmed");

    const other = await signInInOtherTab(app, account, "after-lost-erasure");
    await expect(page.getByTestId("privacy-erase-dialog")).toHaveCount(0);
    await expect(page.getByTestId("privacy-erase-session-changed")).toContainText(
      app.t("privacy.erase.sessionChanged"),
    );
    await expect(page.getByText(app.t("privacy.erase.failed"))).toHaveCount(0);
    await page.getByTestId("privacy-erase-back").click();
    await expect(page.getByTestId("privacy-candidate-email")).toHaveText(other.email);
    await app.expectGlobalCriteria("privacy.home.title", { apiRequests: [...baseRequests, erasureUrl] });
    await other.tab.close();
  });
});
