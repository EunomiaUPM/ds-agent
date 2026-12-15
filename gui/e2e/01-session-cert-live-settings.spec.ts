import { expect, test } from "@playwright/test";
import {
  ENV,
  assertCleanPageHealth,
  attachPageHealthMonitor,
  generateTestPemBundle,
  openAdmin,
} from "./helpers";

test.describe("Golden Journey 1 — Session, Certificate & Live Runtime Settings", () => {
  test("signs in, updates RuntimeSettings, rotates identity certificate and persists across reload", async ({
    page,
    request,
  }) => {
    const health = attachPageHealthMonitor(page);

    await openAdmin(page, request, ENV.providerBase, "/keystore/config");
    await expect(page.getByText("Runtime settings")).toBeVisible();

    // 1. If the agent started on the default test certificate, verify TestCertificateBanner renders.
    const testCertBanner = page.getByText(/Test certificate in use/i);
    if (await testCertBanner.isVisible({ timeout: 2_000 }).catch(() => false)) {
      await expect(page.getByRole("button", { name: "Keep test certificate" })).toBeVisible();
    }

    // 2. Update live proxy retries in RuntimeSettings and verify immediate persistence.
    const retriesInput = page.locator('input[type="number"]').last();
    await expect(retriesInput).toBeVisible();
    const currentVal = Number(await retriesInput.inputValue()) || 3;
    const nextRetries = currentVal === 5 ? 4 : 5;
    await retriesInput.fill(String(nextRetries));

    const saveBtn = page.getByRole("button", { name: "Save", exact: true });
    await expect(saveBtn).toBeEnabled();
    await saveBtn.click();
    await expect(page.getByText(/Saved, version \d+/i)).toBeVisible();

    // 3. Replace identity certificate with a freshly generated ECDSA P-256 PEM pair.
    const cn = `eunomia-gui-e2e-${Date.now()}`;
    const pem = generateTestPemBundle(cn);

    const replaceOpenBtn = page.getByRole("button", { name: "Replace" }).first();
    await expect(replaceOpenBtn).toBeVisible();
    await replaceOpenBtn.click();

    const dialog = page.getByRole("dialog");
    await expect(dialog.getByText("Load your certificate")).toBeVisible();
    await dialog.locator("textarea").fill(pem.combined);
    await expect(dialog.getByText("certificate ✓")).toBeVisible();
    await expect(dialog.getByText("private key ✓")).toBeVisible();

    await dialog.getByRole("button", { name: "Replace", exact: true }).click();
    await expect(page.getByText(new RegExp(cn))).toBeVisible();

    // 4. Reload browser and confirm both the rotated certificate and live setting persisted.
    await page.reload();
    await expect(page.getByText("Runtime settings")).toBeVisible();
    await expect(page.getByText(new RegExp(cn))).toBeVisible();
    await expect(page.locator('input[type="number"]').last()).toHaveValue(String(nextRetries));

    assertCleanPageHealth(health);
  });
});
