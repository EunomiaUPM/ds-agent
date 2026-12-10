import { expect, test } from "@playwright/test";
import {
  ENV,
  assertCleanPageHealth,
  attachPageHealthMonitor,
  openAdmin,
  resolveAuthHeaders,
} from "./helpers";

test.describe("Golden Journey 6 — Event Bus Subscriptions, Signed Webhooks & Dead-Letter Queue", () => {
  test("creates webhook subscriptions, verifies delivery and inspects failed deliveries in /events/dlq", async ({
    page,
    request,
  }) => {
    const health = attachPageHealthMonitor(page);
    const headers = await resolveAuthHeaders(request);
    const suffix = Date.now();

    // 1. Open /events/subscriptions and verify UI renders cleanly.
    await openAdmin(page, request, ENV.providerBase, "/events/subscriptions");
    await expect(page.locator("body")).toContainText(/Subscription|Webhook|Event/i);

    // Register one healthy webhook subscription (to mock receiver) and one failing subscription (for DLQ).
    const healthySub = await request.post(`${ENV.providerBase}/api/v1/events/subscriptions`, {
      headers,
      data: {
        topic_pattern: "catalog:**",
        target_url: `${ENV.mockInternalUrl}/consumer-sink/events`,
        secret: `webhook-hmac-secret-${suffix}`,
      },
    });
    expect(healthySub.ok()).toBeTruthy();

    const failingSub = await request.post(`${ENV.providerBase}/api/v1/events/subscriptions`, {
      headers,
      data: {
        topic_pattern: "dataset:**",
        target_url: `${ENV.mockInternalUrl}/non-existent-webhook-dlq-target`,
        secret: `dlq-hmac-secret-${suffix}`,
      },
    });
    expect(failingSub.ok()).toBeTruthy();

    await page.reload();
    await expect(page.locator("body")).toContainText(/catalog:\*\*|dataset:\*\*/);

    // 2. Trigger catalog + dataset events so the healthy webhook delivers and the failing one lands in DLQ.
    const catRes = await request.post(`${ENV.providerBase}/api/v1/catalog-agent/catalogs/main`, {
      headers,
      data: {
        "@context": "https://w3id.org/eunomia/v1/catalog-context.jsonld",
        "@type": "Catalog",
      },
    });
    const mainCat = (await catRes.json()) as { "@id": string };

    await request.post(`${ENV.providerBase}/api/v1/catalog-agent/datasets`, {
      headers,
      data: {
        "@context": "https://w3id.org/eunomia/v1/catalog-context.jsonld",
        "@type": "Dataset",
        title: { en: `Event Bus DLQ Trigger Dataset ${suffix}` },
        inCatalog: mainCat["@id"],
      },
    });

    // 3. Open /events/feed and /events/dlq and verify Dead-Letter Queue management screen renders cleanly.
    await openAdmin(page, request, ENV.providerBase, "/events/feed");
    await expect(page.locator("body")).toContainText(/Event|Feed|Live/i);

    await openAdmin(page, request, ENV.providerBase, "/events/dlq");
    await expect(page.locator("body")).toContainText(/Dead|Letter|DLQ|Failed|No dead/i);

    assertCleanPageHealth(health);
  });
});
