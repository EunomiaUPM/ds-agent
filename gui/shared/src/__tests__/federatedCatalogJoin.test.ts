import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  joinIndexedCatalogs,
  type FederatedParticipant,
} from "shared/src/data/useFederatedCatalog";
import type { FederatedCatalogParticipant } from "shared/src/data/orval/model";

const listed = (id: string, nick: string, type = "Agent"): FederatedParticipant => ({
  participant_id: id,
  participant_nick: nick,
  participant_type: type,
  base_url: `http://${nick}:1200`,
});

const indexed = (id: string, dsp?: string): FederatedCatalogParticipant => ({
  participant_id: id,
  dsp_url: dsp,
});

describe("joinIndexedCatalogs", () => {
  it("keeps the authority's name and base URL and marks the agent as crawled", () => {
    const [agent] = joinIndexedCatalogs(
      [indexed("did:web:a", "http://10.0.0.1:1200/dsp/current")],
      [listed("did:web:a", "alpha")],
    );

    assert.equal(agent.participant_nick, "alpha");
    assert.equal(agent.base_url, "http://alpha:1200");
    assert.equal(agent.dsp_url, "http://10.0.0.1:1200/dsp/current");
    assert.equal(agent.indexed, true);
    assert.equal("cached_catalog" in agent, false);
  });

  it("reaches an agent the authority does not list at the origin of its DSP endpoint", () => {
    const did = "did:jwk:eyJlIjoiQVFBQiIsImt0eSI6IlJTQSJ9-long-enough";
    const [agent] = joinIndexedCatalogs([indexed(did, "http://127.0.0.1:1100/dsp/current")], []);

    assert.equal(agent.participant_id, did);
    assert.equal(agent.participant_type, "Agent");
    assert.equal(agent.base_url, "http://127.0.0.1:1100");
    assert.ok(agent.participant_nick.includes("…"), agent.participant_nick);
  });

  it("lists only the crawled agents: the authority's other entries are left out", () => {
    const agents = joinIndexedCatalogs(
      [indexed("did:web:z"), indexed("did:web:a")],
      [
        listed("did:web:a", "alpha"),
        listed("did:web:z", "zulu"),
        listed("did:web:fc", "FederatedCatalog"),
        listed("did:web:auth", "authority", "Authority"),
      ],
    );

    assert.deepEqual(
      agents.map((a) => a.participant_nick),
      ["alpha", "zulu"],
    );
  });
});
