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
  entry("policy.action", "eunomia:discover", { includedIn: "odrl:use" }),
  entry("policy.left_operand", "odrl:count", { kind: "number" }),
  entry("policy.left_operand", "eunomia:participant", { kind: "concept" }),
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

  it("offers offers only use and read, governance only discover", () => {
    assert.deepEqual(
      vocabulary.actionsFor("offer").map((t) => t.value),
      ["read", "use"],
    );
    assert.deepEqual(
      vocabulary.actionsFor("governance").map((t) => t.key),
      ["eunomia:discover"],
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
