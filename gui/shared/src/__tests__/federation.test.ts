import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  ENROLLMENT_TYPE,
  accessFor,
  datasetSource,
  listedParticipants,
  standingOf,
} from "shared/src/lib/federation";
import type { Federation } from "shared/src/data/orval/model/federation";
import type { SentGrant } from "shared/src/data/orval/model/sentGrant";

const CATALOG = "https://w3id.org/gnap4ds/catalog";
const enroll = { type: ENROLLMENT_TYPE, locations: ["https://fc.example/api/v1/participants"] };
const read = { type: CATALOG, locations: ["https://fc.example/api/v1/federated-catalog"] };

const federation: Federation = {
  url: "https://fc.example",
  did: "did:web:fc.example",
  name: "Federation",
  access_url: "https://fc.example/api/v1/gate/access",
  read_url: read.locations[0],
  registry_url: enroll.locations[0],
  enrollment_access: [enroll],
  read_access: [read],
};

const grant = (id: string, status: string, granted: object[] = []) =>
  ({ id, status, granted, participant_id: federation.did }) as unknown as SentGrant;

describe("federation standing (federation.ts)", () => {
  it("is enrolled while an approved grant holds the enrollment", () => {
    const standing = standingOf(
      [grant("g2", "Approved", [read]), grant("g1", "Approved", [enroll])],
      false,
    );
    assert.equal(standing.enrollment, "enrolled");
    assert.equal(standing.read, true);
    assert.deepEqual(
      standing.enrolling.map((g) => g.id),
      ["g1"],
    );
  });

  it("tells a request on its way from an enrollment of another user", () => {
    assert.equal(standingOf([grant("g1", "Pending")], false).enrollment, "in-progress");
    assert.equal(standingOf([grant("g1", "Finalized", [enroll])], true).enrollment, "elsewhere");
    assert.equal(standingOf([], false).enrollment, "none");
  });

  it("asks again for what the user holds, since auth presents the latest grant", () => {
    const enrolled = standingOf([grant("g1", "Approved", [enroll])], false);
    assert.deepEqual(accessFor(federation, "read", enrolled), [enroll, read]);
    const reader = standingOf([grant("g1", "Approved", [read])], false);
    assert.deepEqual(accessFor(federation, "enroll", reader), [enroll, read]);
    assert.deepEqual(accessFor(federation, "enroll", standingOf([], false)), [enroll]);
  });
});

describe("dataset source (federation.ts)", () => {
  const copy = { "@id": "urn:dataset:1" };

  it("prefers what the participant offers now", () => {
    assert.equal(datasetSource({ live: copy, answered: true, copy }), "live");
    assert.equal(datasetSource({ live: copy, answered: true }), "live");
  });

  it("shows the copy until the participant is read", () => {
    assert.equal(datasetSource({ answered: false, copy }), "copy");
  });

  it("tells a dataset the participant no longer offers", () => {
    assert.equal(datasetSource({ answered: true, copy }), "withdrawn");
    assert.equal(datasetSource({ answered: true }), "none");
  });
});

describe("federated listing (federation.ts)", () => {
  it("maps each enrolled participant to a catalog-browser participant", () => {
    const [provider, refused] = listedParticipants({
      catalog: { id: federation.did, name: "Federation" },
      participants: [
        {
          participant_id: "did:web:provider.example",
          name: "Provider",
          dsp_url: "https://provider.example:8443/dsp/current",
          enrolled_at: "2026-12-22T10:00:00Z",
          crawl: { state: "ok", crawled_at: "2026-12-22T10:01:00Z" },
          catalog: { "@type": "Catalog" },
        },
        { participant_id: "did:jwk:x", crawl: { state: "no_access", error: "refused" } },
      ],
    });
    assert.equal(provider.participant_nick, "Provider");
    assert.equal(provider.base_url, "https://provider.example:8443");
    assert.equal(provider.enrolled_at, "2026-12-22T10:00:00Z");
    assert.deepEqual(provider.federated_catalog, { "@type": "Catalog" });
    assert.equal(refused.participant_nick, "did:jwk:x");
    assert.equal(refused.base_url, "");
    assert.equal(refused.federated_catalog, undefined);
    assert.equal(refused.crawl?.state, "no_access");
  });
});
