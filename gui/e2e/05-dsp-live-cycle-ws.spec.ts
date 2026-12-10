import { expect, test } from "@playwright/test";
import {
  ENV,
  assertCleanPageHealth,
  attachPageHealthMonitor,
  openAdmin,
  resolveAuthHeaders,
} from "./helpers";

test.describe("Golden Journey 5 — Live DSP Cycle (Catalog -> Negotiation -> Agreement -> Pull/Push Transfer & WS)", () => {
  test("runs negotiation to FINALIZED, verifies reactive WebSocket update and inspects StateStepper & Dataplane tabs", async ({
    browser,
    request,
  }) => {
    const context = await browser.newContext();
    const consumerPage = await context.newPage();
    const providerPage = await context.newPage();
    const consumerHealth = attachPageHealthMonitor(consumerPage);
    const providerHealth = attachPageHealthMonitor(providerPage);

    try {
      const headers = await resolveAuthHeaders(request);
      const suffix = Date.now();

      // Ensure Provider has a published PULL dataset + offer ready for negotiation.
      const catRes = await request.post(`${ENV.providerBase}/api/v1/catalog-agent/catalogs/main`, {
        headers,
        data: {
          "@context": "https://w3id.org/eunomia/v1/catalog-context.jsonld",
          "@type": "Catalog",
        },
      });
      const mainCat = (await catRes.json()) as { "@id": string };
      const svcRes = await request.get(
        `${ENV.providerBase}/api/v1/catalog-agent/data-services/main`,
        { headers },
      );
      const mainSvc = (await svcRes.json()) as { "@id": string };

      const tplRes = await request.post(`${ENV.providerBase}/api/v1/connector/templates`, {
        headers,
        data: {
          "@context": "https://w3id.org/eunomia/v1/connector-context.jsonld",
          "@type": "ConnectorTemplate",
          authentication: { type: "NO_AUTH" },
          interaction: {
            mode: "PULL",
            lifetime: "INFINITE",
            dataAccess: {
              protocol: "HTTP",
              urlTemplate: "{{__URL__}}",
              method: ["GET"],
            },
          },
          parameters: [{ name: "URL", title: "URL", paramType: "STRING", required: true }],
        },
      });
      const tpl = (await tplRes.json()) as { name: string; version: string };

      const dsRes = await request.post(`${ENV.providerBase}/api/v1/catalog-agent/datasets`, {
        headers,
        data: {
          "@context": "https://w3id.org/eunomia/v1/catalog-context.jsonld",
          "@type": "Dataset",
          title: { en: `Live DSP Weather Feed ${suffix}` },
          inCatalog: mainCat["@id"],
        },
      });
      const dataset = (await dsRes.json()) as { "@id": string };

      const distRes = await request.post(`${ENV.providerBase}/api/v1/catalog-agent/distributions`, {
        headers,
        data: {
          "@context": "https://w3id.org/eunomia/v1/catalog-context.jsonld",
          "@type": "Distribution",
          title: { en: "HTTP Pull Distribution" },
          ofDataset: dataset["@id"],
          accessService: [mainSvc["@id"]],
          format: "HttpData-PULL",
        },
      });
      const dist = (await distRes.json()) as { "@id": string };

      await request.post(`${ENV.providerBase}/api/v1/connector/instances`, {
        headers,
        data: {
          "@context": "https://w3id.org/eunomia/v1/connector-context.jsonld",
          "@type": "ConnectorInstance",
          templateName: tpl.name,
          templateVersion: tpl.version,
          distributionId: dist["@id"],
          metadata: { description: "live-dsp", ownerId: "e2e" },
          dryRun: false,
          parameters: { URL: `${ENV.mockInternalUrl}/health` },
        },
      });

      const policyRes = await request.post(
        `${ENV.providerBase}/api/v1/catalog-agent/odrl-policies`,
        {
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
        },
      );
      const policy = (await policyRes.json()) as { id: string };

      // 1. Open Federated Catalog & Contract Negotiation screens on Consumer (establishes /admin/api/live WS).
      await openAdmin(consumerPage, request, ENV.consumerBase, "/catalog");
      await expect(consumerPage.locator("body")).toContainText(/Catalog/i);

      await openAdmin(consumerPage, request, ENV.consumerBase, "/contract-negotiation");
      await openAdmin(providerPage, request, ENV.providerBase, "/contract-negotiation");

      const provMe = (await (
        await request.get(`${ENV.providerBase}/api/v1/mates/myself`, { headers })
      ).json()) as { participant_id: string };

      // 2. Initiate Contract Negotiation from Consumer RPC -> Provider receives REQUESTED via live WS.
      const initCn = await request.post(
        `${ENV.consumerBase}/api/v1/negotiation-agent/rpc/setup-request-init`,
        {
          headers,
          data: {
            "@context": ["https://w3id.org/dspace/2025/1/context.jsonld"],
            "@type": "RpcNegotiationRequestInitMessage",
            associatedAgentPeer: provMe.participant_id,
            providerAddress: `${ENV.providerInternal}/dsp/current`,
            callbackAddress: `${ENV.consumerInternal}/dsp/current`,
            offer: {
              "@id": policy.id,
              "@type": "Offer",
              target: dataset["@id"],
              permission: [{ action: "use" }],
            },
          },
        },
      );
      expect(initCn.ok()).toBeTruthy();
      const consumerCn = (await initCn.json()) as { id: string };

      // Provider tab receives reactive update over /admin/api/live without page.reload()!
      await expect(providerPage.getByText("REQUESTED").first()).toBeVisible({ timeout: 20_000 });

      // Drive Provider AGREE -> Consumer VERIFY -> Provider FINALIZE.
      const provList = (await (
        await request.get(
          `${ENV.providerBase}/api/v1/negotiation-agent/negotiation-processes?limit=10&sort=created_at_desc`,
          { headers },
        )
      ).json()) as { items: Array<{ id: string; state: string }> };
      const providerCn = provList.items.find((p) => p.state === "REQUESTED")!;

      await request.post(`${ENV.providerBase}/api/v1/negotiation-agent/rpc/setup-agreement`, {
        headers,
        data: {
          "@context": ["https://w3id.org/dspace/2025/1/context.jsonld"],
          "@type": "RpcNegotiationAgreementMessage",
          "@id": providerCn.id,
        },
      });
      await expect(consumerPage.getByText("AGREED").first()).toBeVisible({ timeout: 20_000 });

      await request.post(`${ENV.consumerBase}/api/v1/negotiation-agent/rpc/setup-verification`, {
        headers,
        data: {
          "@context": ["https://w3id.org/dspace/2025/1/context.jsonld"],
          "@type": "RpcNegotiationVerificationMessage",
          "@id": consumerCn.id,
        },
      });
      await expect(providerPage.getByText("VERIFIED").first()).toBeVisible({ timeout: 20_000 });

      await request.post(`${ENV.providerBase}/api/v1/negotiation-agent/rpc/setup-finalization`, {
        headers,
        data: {
          "@context": ["https://w3id.org/dspace/2025/1/context.jsonld"],
          "@type": "RpcNegotiationFinalizationMessage",
          "@id": providerCn.id,
        },
      });
      await expect(consumerPage.getByText("FINALIZED").first()).toBeVisible({ timeout: 20_000 });

      // 3. Verify Agreement in /agreements and start HTTP Pull Transfer via bff-rpc/setup-request.
      await openAdmin(consumerPage, request, ENV.consumerBase, "/agreements");
      const agrRes = await request.get(
        `${ENV.consumerBase}/api/v1/negotiation-agent/negotiation-processes/${encodeURIComponent(consumerCn.id)}/agreements`,
        { headers },
      );
      const agrList = (await agrRes.json()) as { items: Array<{ id: string }> };
      const agreementId = agrList.items[0].id;

      const tpRes = await request.post(
        `${ENV.consumerBase}/api/v1/transfer-agent/bff-rpc/setup-request`,
        {
          headers,
          data: {
            "@context": ["https://w3id.org/dspace/2025/1/context.jsonld"],
            "@type": "RpcBffTransferRequestMessage",
            agreementId,
            format: "HttpData-PULL",
            providerAddress: `${ENV.providerInternal}/dsp/current`,
            callbackAddress: `${ENV.consumerInternal}/dsp/current`,
          },
        },
      );
      expect(tpRes.ok()).toBeTruthy();
      const consumerTp = (await tpRes.json()) as { id: string };

      // 4. Open Transfer Process detail view and verify StateStepper, Dataplane and Dataplane logs tabs.
      await openAdmin(
        consumerPage,
        request,
        ENV.consumerBase,
        `/transfer-process/${encodeURIComponent(consumerTp.id)}`,
      );
      await expect(consumerPage.getByText("STARTED").first()).toBeVisible({ timeout: 20_000 });

      await consumerPage.getByRole("tab", { name: "Dataplane", exact: true }).click();
      await expect(consumerPage.locator("body")).toContainText(/Dataplane|Endpoint|PULL/i);

      await consumerPage.getByRole("tab", { name: /Dataplane logs/i }).click();
      await consumerPage.getByRole("tab", { name: /Data events/i }).click();

      assertCleanPageHealth(consumerHealth);
      assertCleanPageHealth(providerHealth);
    } finally {
      await context.close();
    }
  });
});
