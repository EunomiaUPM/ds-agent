import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  joinIndexedCatalogs,
  type FederatedParticipant,
} from "shared/src/data/useFederatedCatalog";
import type { DspCatalog, FederatedCatalogEntry } from "shared/src/data/orval/model";

const listed = (id: string, nick: string, type = "Agent"): FederatedParticipant => ({
  participant_id: id,
  participant_nick: nick,
  participant_type: type,
  base_url: `http://${nick}:1200`,
});

const indexed = (id: string, dsp?: string): FederatedCatalogEntry => ({
  participant_id: id,
  dsp_url: dsp,
  catalog: { "@id": `urn:catalog:${id}`, participantId: id } as unknown as DspCatalog,
});

describe("joinIndexedCatalogs", () => {
  it("keeps the authority's name and base URL and adds the Federated Catalog's copy", () => {
    const [agent] = joinIndexedCatalogs(
      [indexed("did:web:a", "http://10.0.0.1:1200/dsp/current")],
      [listed("did:web:a", "alpha")],
    );

    assert.equal(agent.participant_nick, "alpha");
    assert.equal(agent.base_url, "http://alpha:1200");
    assert.equal(agent.dsp_url, "http://10.0.0.1:1200/dsp/current");
    assert.equal(agent.cached_catalog?.["@id"], "urn:catalog:did:web:a");
  });

  it("reaches an agent the authority does not list at the origin of its DSP endpoint", () => {
    const did = "did:jwk:eyJlIjoiQVFBQiIsImt0eSI6IlJTQSJ9-long-enough";
    const [agent] = joinIndexedCatalogs([indexed(did, "http://127.0.0.1:1100/dsp/current")], []);

    assert.equal(agent.participant_id, did);
    assert.equal(agent.participant_type, "Agent");
    assert.equal(agent.base_url, "http://127.0.0.1:1100");
    assert.ok(agent.participant_nick.includes("…"), agent.participant_nick);
  });

  it("lists agents with a catalog first, leaves out non-agents and keeps uncrawled agents", () => {
    const agents = joinIndexedCatalogs(
      [indexed("did:web:z")],
      [
        listed("did:web:a", "alpha"),
        listed("did:web:z", "zulu"),
        listed("did:web:auth", "authority", "Authority"),
      ],
    );

    assert.deepEqual(
      agents.map((a) => [a.participant_nick, !!a.cached_catalog]),
      [
        ["zulu", true],
        ["alpha", false],
      ],
    );
  });
});
