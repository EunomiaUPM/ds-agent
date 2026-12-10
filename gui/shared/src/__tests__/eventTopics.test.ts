import { describe, it } from "node:test";
import assert from "node:assert/strict";
import type { EventEnvelope } from "@eunomia/ui/events";
import { EVENT_INVALIDATIONS, EventTopics, liveEventsUrl } from "shared/src/lib/eventTopics";
import { setApiGatewayBase } from "shared/src/data/orval-mutator";

function makeEvent(
  topic: string,
  payload: Record<string, unknown> = {},
  extra: Record<string, unknown> = {},
): EventEnvelope {
  return {
    id: "evt-1",
    topic,
    crate_name: "transfer-agent",
    schema_version: 1,
    occurred_at: "2026-12-10T00:00:00Z",
    payload,
    ...extra,
  } as unknown as EventEnvelope;
}

describe("EventTopics & live invalidation map (eventTopics.ts)", () => {
  it("describes 2-part and 3-part topics with area prefixes and acronyms", () => {
    assert.equal(EventTopics.describe("transfers:started"), "Transfer started");
    assert.equal(EventTopics.describe("dataset:create"), "Dataset created");
    assert.equal(EventTopics.describe("participants:trust_updated"), "Participant trust updated");
    assert.equal(
      EventTopics.describe("usage_control:pdp:evaluated"),
      "Usage control PDP evaluated",
    );
    assert.equal(
      EventTopics.describe("transfers:process:state_changed"),
      "Transfer process state changed",
    );
    assert.equal(EventTopics.describe("verifications:vp:create"), "VP created");
  });

  it("maps topic prefixes to readable area names", () => {
    assert.equal(EventTopics.area("keystore_secrets:edit"), "Keystore secret");
    assert.equal(EventTopics.area("negotiations:process:state_changed"), "Negotiation");
    assert.equal(EventTopics.area("custom_area:ping"), "custom_area");
  });

  it("resolves deep in-app routes and links for transfers, negotiations, agreements, catalogs, schemas and policies", () => {
    const tp = EventTopics.link(
      makeEvent("transfers:process:state_changed", { transfer_id: "urn:transfer-process:123" }),
    );
    assert.deepEqual(tp, {
      to: "/transfer-process/$transferProcessId",
      params: { transferProcessId: "urn:transfer-process:123" },
      label: "urn:transfer-process:123",
    });

    const cnFromRefs = EventTopics.route(
      makeEvent(
        "offers:create",
        {},
        { correlation: { flow_refs: { negotiation_id: "urn:negotiation-process:abc" } } },
      ),
    );
    assert.deepEqual(cnFromRefs, {
      to: "/contract-negotiation/$cnProcess",
      params: { cnProcess: "urn:negotiation-process:abc" },
    });

    const agr = EventTopics.route(
      makeEvent("agreements:create", { id: "urn:agreement:agr-9" }),
    );
    assert.deepEqual(agr, {
      to: "/agreements/$agreementId",
      params: { agreementId: "urn:agreement:agr-9" },
    });

    const cat = EventTopics.route(
      makeEvent("catalog:edit", { "@id": "urn:catalog:main" }),
    );
    assert.deepEqual(cat, {
      to: "/catalog/$catalogId",
      params: { catalogId: "urn:catalog:main" },
    });

    const schema = EventTopics.route(
      makeEvent("schema:create", { id: "urn:schema:telemetry/1" }),
    );
    assert.deepEqual(schema, {
      to: "/my-catalog/schemas/$schemaId",
      params: { schemaId: "urn:schema:telemetry" },
    });

    const policyTpl = EventTopics.route(
      makeEvent("policies:template:create", { id: "eu-restricted@1.2.0" }),
    );
    assert.deepEqual(policyTpl, {
      to: "/my-catalog/policies/$templateId",
      params: { templateId: "eu-restricted" },
    });

    assert.equal(EventTopics.route(makeEvent("dataplane:heartbeat", {})), undefined);
  });

  it("wires invalidation keys for every core domain prefix and builds ws/wss live URLs", () => {
    const byPrefix = new Map(EVENT_INVALIDATIONS);
    assert.deepEqual(byPrefix.get("transfers:"), ["/transfers/"]);
    assert.deepEqual(byPrefix.get("agreements:"), ["/agreements"]);
    assert.deepEqual(byPrefix.get("schema:"), ["/schemas"]);
    assert.deepEqual(byPrefix.get("keystore_parameters:"), ["/keystore"]);
    assert.ok(byPrefix.get("grants:")?.includes("/mates"));

    setApiGatewayBase("http://127.0.0.1:1200/admin/api");
    assert.equal(liveEventsUrl(), "ws://127.0.0.1:1200/admin/api/live");

    setApiGatewayBase("https://provider.dataspace.example/");
    assert.equal(liveEventsUrl(), "wss://provider.dataspace.example/admin/api/live");
  });
});
