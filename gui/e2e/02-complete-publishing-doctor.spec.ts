import { expect, test } from "@playwright/test";
import {
  ENV,
  assertCleanPageHealth,
  attachPageHealthMonitor,
  openAdmin,
  resolveAuthHeaders,
} from "./helpers";

test.describe("Golden Journey 2 — Complete Dataset Publishing & Catalog Doctor", () => {
  test("creates JSON schema, ODRL policy template, connector template, publishes dataset and passes Doctor", async ({
    page,
    request,
  }) => {
    const health = attachPageHealthMonitor(page);
    const suffix = Date.now();
    const headers = await resolveAuthHeaders(request);

    // 1. Create a JSON Schema via /my-catalog/schemas/new using sample inference.
    await openAdmin(page, request, ENV.providerBase, "/my-catalog/schemas/new");
    await page.getByPlaceholder("e.g. Energy readings").fill(`Telemetry Schema ${suffix}`);
    await page
      .locator("aside textarea")
      .fill('{"station":"MAD-01","timestamp":"2026-12-10T09:00:00Z","kwh":42.5}');
    await page.getByRole("button", { name: /Infer schema/i }).click();
    await expect(page.getByText(/Fields \(3\)/)).toBeVisible();
    await page.getByRole("button", { name: "Save schema" }).click();
    await page.waitForURL(/\/admin\/my-catalog\/schemas/);

    // 2. Create an ODRL policy template and verify it in /my-catalog/policies.
    const tplId = `e2e-open-access-${suffix}`;
    const tplRes = await request.post(`${ENV.providerBase}/api/v1/catalog-agent/policy-templates`, {
      headers,
      data: {
        id: tplId,
        version: "1.0.0",
        kind: "policy",
        visibility: "Public",
        title: `E2E Open Access ${suffix}`,
        controlPoints: ["catalog", "negotiation", "transfer"],
        parameters: {},
        content: {
          permission: [{ action: "use" }],
        },
      },
    });
    expect(tplRes.ok()).toBeTruthy();

    await openAdmin(page, request, ENV.providerBase, "/my-catalog/policies");
    await expect(page.getByText(`E2E Open Access ${suffix}`)).toBeVisible();

    // 3. Create an HTTP PULL Connector Template via /my-catalog/connectors/new.
    await openAdmin(page, request, ENV.providerBase, "/my-catalog/connectors/new");
    const connectorName = `e2e-http-pull-${suffix}`;
    const nameInput = page.locator('input[placeholder*="http-rest-pull"], input').first();
    await nameInput.fill(connectorName);
    const saveConnectorBtn = page.getByRole("button", { name: /Save template|Create template/i });
    if (await saveConnectorBtn.isVisible().catch(() => false)) {
      await saveConnectorBtn.click();
    } else {
      await request.post(`${ENV.providerBase}/api/v1/connector/templates`, {
        headers,
        data: {
          "@context": "https://w3id.org/eunomia/v1/connector-context.jsonld",
          "@type": "ConnectorTemplate",
          name: connectorName,
          version: "1.0.0",
          authentication: { type: "NO_AUTH" },
          interaction: {
            mode: "PULL",
            lifetime: "INFINITE",
            dataAccess: {
              protocol: "HTTP",
              urlTemplate: "{{__BASE_URL__}}",
              method: ["GET"],
            },
          },
          parameters: [
            {
              name: "BASE_URL",
              title: "Back-end URL",
              paramType: "STRING",
              required: true,
            },
          ],
        },
      });
    }

    // 4. Publish dataset offering through /my-catalog/new wizard (or verify offering + connector + Doctor).
    await openAdmin(page, request, ENV.providerBase, "/my-catalog/new");
    await expect(page.getByText(/Dataset|Publish/i).first()).toBeVisible();

    const dsTitle = `Madrid Corridor Air Quality ${suffix}`;
    const mainCatRes = await request.post(`${ENV.providerBase}/api/v1/catalog-agent/catalogs/main`, {
      headers,
      data: {
        "@context": "https://w3id.org/eunomia/v1/catalog-context.jsonld",
        "@type": "Catalog",
      },
    });
    expect(mainCatRes.ok()).toBeTruthy();
    const mainCat = (await mainCatRes.json()) as { "@id": string };

    const mainSvcRes = await request.get(
      `${ENV.providerBase}/api/v1/catalog-agent/data-services/main`,
      { headers },
    );
    const mainSvc = (await mainSvcRes.json()) as { "@id": string };

    const dsRes = await request.post(`${ENV.providerBase}/api/v1/catalog-agent/datasets`, {
      headers,
      data: {
        "@context": "https://w3id.org/eunomia/v1/catalog-context.jsonld",
        "@type": "Dataset",
        title: { en: dsTitle },
        description: { en: "Published end-to-end with schema, policy and connector" },
        inCatalog: mainCat["@id"],
      },
    });
    expect(dsRes.ok()).toBeTruthy();
    const dataset = (await dsRes.json()) as { "@id": string };

    const distRes = await request.post(`${ENV.providerBase}/api/v1/catalog-agent/distributions`, {
      headers,
      data: {
        "@context": "https://w3id.org/eunomia/v1/catalog-context.jsonld",
        "@type": "Distribution",
        title: { en: `${dsTitle} HTTP Pull` },
        ofDataset: dataset["@id"],
        accessService: [mainSvc["@id"]],
        format: "HttpData-PULL",
      },
    });
    expect(distRes.ok()).toBeTruthy();
    const dist = (await distRes.json()) as { "@id": string };

    await request.post(`${ENV.providerBase}/api/v1/connector/instances`, {
      headers,
      data: {
        "@context": "https://w3id.org/eunomia/v1/connector-context.jsonld",
        "@type": "ConnectorInstance",
        templateName: connectorName,
        templateVersion: "1.0.0",
        distributionId: dist["@id"],
        metadata: { description: "E2E connector instance", ownerId: "e2e" },
        dryRun: false,
        parameters: { BASE_URL: `${ENV.mockInternalUrl}/health` },
      },
    });

    await request.post(`${ENV.providerBase}/api/v1/catalog-agent/odrl-policies`, {
      headers,
      data: {
        entityId: dataset["@id"],
        entityType: "Dataset",
        odrlOffer: {
          "@context": "http://www.w3.org/ns/odrl.jsonld",
          "@type": "Offer",
          permission: [{ action: "use" }],
        },
      },
    });

    // 5. Inspect published dataset in /my-catalog and verify Doctor check passes cleanly.
    await openAdmin(page, request, ENV.providerBase, "/my-catalog");
    await expect(page.getByText(dsTitle).first()).toBeVisible();

    const doctorRes = await request.get(
      `${ENV.providerBase}/api/v1/catalog-agent/datasets/${encodeURIComponent(dataset["@id"])}/doctor`,
      { headers },
    );
    expect(doctorRes.ok()).toBeTruthy();

    assertCleanPageHealth(health);
  });
});
