// What policy editors offer, read from the agent's extension registry.
import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { PolicyVocabulary } from "shared/src/data/policyVocabulary";
import type { ExtensionEntry } from "shared/src/data/orval/model";

const entry = (point: string, key: string, details: Record<string, unknown> = {}) =>
  ({ point, key, origin: "core", modality: "native", description: key, details }) as ExtensionEntry;

const vocabulary = new PolicyVocabulary([
  entry("policy.action", "odrl:use", { includedIn: null }),
  entry("policy.action", "odrl:read", { includedIn: "odrl:use" }),
  entry("policy.action", "eunomia:discover", {
    includedIn: "eunomia:negotiate",
    family: "governance",
  }),
  entry("policy.action", "eunomia:negotiate", { includedIn: null, family: "governance" }),
  entry("policy.left_operand", "odrl:count", { kind: "number", needs: ["Usage"] }),
  entry("policy.left_operand", "eunomia:participant", { kind: "concept", needs: ["Peer"] }),
  entry("policy.operator", "odrl:eq", { accepts: ["number", "concept"] }),
  entry("policy.operator", "odrl:lt", { accepts: ["number"] }),
  entry("policy.operator", "odrl:isA", { accepts: ["concept"] }),
  entry("checkpoint", "negotiation.dsp.contract_request"),
]);

describe("PolicyVocabulary", () => {
  it("reads any spelling of a term as its registry key", () => {
    assert.equal(PolicyVocabulary.key("count"), "odrl:count");
    assert.equal(PolicyVocabulary.key("http://www.w3.org/ns/odrl/2/count"), "odrl:count");
    assert.equal(
      PolicyVocabulary.key("https://w3id.org/eunomia/v1/participant"),
      "eunomia:participant",
    );
  });

  it("offers offers only contract actions, governance only capabilities", () => {
    assert.deepEqual(
      vocabulary.actionsFor("offer").map((t) => t.value),
      ["read", "use"],
    );
    assert.deepEqual(
      vocabulary.actionsFor("governance").map((t) => t.key),
      ["eunomia:discover", "eunomia:negotiate"],
    );
  });

  it("offers only the operators that compare what the left operand measures", () => {
    assert.deepEqual(
      vocabulary.operatorsFor("count").map((t) => t.value),
      ["eq", "lt"],
    );
    assert.deepEqual(
      vocabulary.operatorsFor("eunomia:participant").map((t) => t.value),
      ["eq", "isA"],
    );
  });

  it("lets governance measure only what is known before there is an offer", () => {
    assert.equal(vocabulary.governs("eunomia:participant"), true);
    assert.equal(vocabulary.governs("odrl:count"), false);
    assert.equal(vocabulary.governs("ovc:credentialSubjectType"), false);
  });

  it("does not know left operands the engine does not measure", () => {
    assert.equal(vocabulary.leftOperand("odrl:spatial"), undefined);
    assert.equal(PolicyVocabulary.knows(vocabulary.leftOperands, "purpose"), false);
    assert.equal(PolicyVocabulary.knows(vocabulary.leftOperands, "odrl:count"), true);
  });

  it("reads kind groups from agents that publish them", () => {
    const old = new PolicyVocabulary([
      entry("policy.left_operand", "odrl:count", { kind: "number" }),
      entry("policy.operator", "odrl:lt", { accepts: ["Ordered"] }),
      entry("policy.operator", "odrl:isA", { accepts: ["Concept"] }),
    ]);
    assert.deepEqual(
      old.operatorsFor("count").map((t) => t.value),
      ["lt"],
    );
  });
});
