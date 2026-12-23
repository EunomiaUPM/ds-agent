import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { presentBody, type ResolvedPresentation } from "shared/src/data/presentation";
import { defaultWays, requestEntries, requestedCredentials } from "shared/src/lib/presentation";

// The shape the agent's resolve returns: the wallet's OpenID4VP request, `dcql_query` at its top.
const resolved = (dcql_query: unknown, preview?: ResolvedPresentation["preview"]) =>
  ({
    uri: "openid4vp://authorize?client_id=decentralized_identifier%3Adid%3Ajwk%3Acatalog",
    request: {
      client_id: "decentralized_identifier:did:jwk:catalog",
      response_uri: "https://catalog.example/api/v1/verifier/verify/state",
      nonce: "nonce",
      state: "state",
      dcql_query,
    },
    verifier: { state: "verified", did: "did:jwk:catalog" },
    preview,
  }) as ResolvedPresentation;

const participant = {
  credentials: [
    {
      id: "DataSpaceParticipant",
      format: "jwt_vc_json",
      meta: { type_values: [["DataSpaceParticipant"]] },
    },
  ],
};

describe("presentation requests", () => {
  it("reads the credentials of the request's DCQL query", () => {
    assert.deepEqual(requestedCredentials(resolved(participant)), [[["DataSpaceParticipant"]]]);
  });

  it("offers the held credential by default", () => {
    const entries = requestEntries(
      resolved(participant, {
        available: {
          DataSpaceParticipant: [
            { id: "urn:uuid:vc", types: ["VerifiableCredential", "DataSpaceParticipant"] },
          ],
        },
        default: { DataSpaceParticipant: ["urn:uuid:vc"] },
      }),
    );
    assert.deepEqual(entries, [
      {
        kind: "required",
        ways: [
          {
            types: ["DataSpaceParticipant"],
            picks: { DataSpaceParticipant: ["urn:uuid:vc"] },
            missing: [],
          },
        ],
      },
    ]);
    assert.deepEqual(defaultWays(entries!, { DataSpaceParticipant: ["urn:uuid:vc"] }), [0]);
  });

  it("reads one entry per required credential set", () => {
    const query = {
      credentials: [
        { id: "a", format: "jwt_vc_json", meta: { type_values: [["A"]] } },
        { id: "b", format: "jwt_vc_json", meta: { type_values: [["B"]] } },
      ],
      credential_sets: [{ options: [["a"], ["b"]], required: true }],
    };
    assert.deepEqual(requestedCredentials(resolved(query)), [[["A"], ["B"]]]);
  });

  it("asks for nothing it cannot read", () => {
    assert.deepEqual(requestedCredentials({ ...resolved(participant), request: null }), []);
  });

  it("always sends a JSON body: the choice, or none for the wallet's own", () => {
    assert.deepEqual(presentBody(), {});
    assert.deepEqual(presentBody({ DataSpaceParticipant: ["urn:uuid:vc"] }), {
      choice: { DataSpaceParticipant: ["urn:uuid:vc"] },
    });
  });
});
