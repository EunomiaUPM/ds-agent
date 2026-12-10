import { expect, test } from "@playwright/test";
import { ENV, assertCleanPageHealth, attachPageHealthMonitor, openAdmin } from "./helpers";

test.describe("Golden Journey 4 — Identity, Authority Credentials & Peer Connections", () => {
  test("discovers authority/peer DIDs, initiates peer onboarding and verifies incoming review & participants", async ({
    browser,
    request,
  }) => {
    const consumerContext = await browser.newContext();
    const providerContext = await browser.newContext();
    const consumerPage = await consumerContext.newPage();
    const providerPage = await providerContext.newPage();
    const consumerHealth = attachPageHealthMonitor(consumerPage);
    const providerHealth = attachPageHealthMonitor(providerPage);

    try {
      // 1. Authority screen (/authority/new) on Consumer: verify Authority Connection form & optional discovery.
      await openAdmin(consumerPage, request, ENV.consumerBase, "/authority/new");
      await expect(consumerPage.getByText("Authority Connection")).toBeVisible();

      const authorityProbe = await request
        .get(`${ENV.authorityUrl}/.well-known/openid-credential-issuer`)
        .catch(() => null);
      if (authorityProbe && authorityProbe.ok()) {
        const closeWizard = consumerPage.getByRole("button", { name: /close|skip/i }).first();
        if (await closeWizard.isVisible({ timeout: 1_000 }).catch(() => false)) {
          await closeWizard.click();
        }
        await consumerPage
          .getByPlaceholder("https://authority.example.com")
          .fill(ENV.authorityUrl);
        await consumerPage.getByPlaceholder("e.g. Heimdall").fill("Heimdall QA");
        await consumerPage.getByRole("button", { name: "Find authority" }).click();
        await expect(consumerPage.getByText("Authority verified")).toBeVisible();
      }

      // 2. Sent connection (/connections/sent/new) on Consumer -> discover Provider & initiate onboarding.
      await openAdmin(consumerPage, request, ENV.consumerBase, "/connections/sent/new");
      await expect(consumerPage.getByText("Participant Connection")).toBeVisible();

      // Browser discovery runs from host chromium against ENV.providerBase.
      await consumerPage
        .getByPlaceholder("https://provider.example.com")
        .fill(ENV.providerBase);
      await consumerPage.getByPlaceholder("Acme Provider").fill("Eunomia Provider QA");
      await consumerPage.getByRole("button", { name: "Find provider" }).click();
      await expect(consumerPage.getByText("Provider verified")).toBeVisible();

      await consumerPage.getByRole("button", { name: "Initiate Onboarding" }).click();
      await consumerPage.waitForURL(/\/admin\/connections\/sent/);

      // 3. Provider inspects /connections/received (Incoming Requests) and /participants.
      await openAdmin(providerPage, request, ENV.providerBase, "/connections/received");
      await expect(providerPage.getByText("Incoming Requests")).toBeVisible();

      const detailsLink = providerPage.getByRole("link", { name: /Details/i }).first();
      if (await detailsLink.isVisible({ timeout: 5_000 }).catch(() => false)) {
        await detailsLink.click();
        await expect(providerPage.locator("body")).toContainText(/Request|Credential|Status/i);
      }

      await openAdmin(providerPage, request, ENV.providerBase, "/participants");
      await expect(providerPage.locator("body")).toContainText(/Participant/i);

      assertCleanPageHealth(consumerHealth);
      assertCleanPageHealth(providerHealth);
    } finally {
      await consumerContext.close();
      await providerContext.close();
    }
  });
});
