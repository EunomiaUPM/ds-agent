// What policy editors offer, read from the agent's extension registry.
import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { PolicyVocabulary } from "shared/src/data/policyVocabulary";
import type { ExtensionEntry } from "shared/src/data/orval/model";

const entry = (
  point: string,
  key: string,
  details: Record<string, unknown> = {},
  origin = "core",
) => ({ point, key, origin, modality: "native", description: key, details }) as ExtensionEntry;

const ETH = "https://w3id.org/hegel-odrl/ns/ethics/";
const OVC = "https://w3id.org/gaia-x/ovc/1/";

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
  entry("policy.operator", "odrl:eq", { accepts: ["number", "concept", "bool"] }),
  entry("policy.operator", "odrl:lt", { accepts: ["number"] }),
  entry("policy.operator", "odrl:isA", { accepts: ["concept"] }),
  entry("policy.operator", "odrl:isAnyOf", { accepts: ["number", "concept"] }),
  entry("checkpoint", "negotiation.dsp.contract_request"),
]);

const withPackages = new PolicyVocabulary([
  entry("policy.action", "odrl:use", { includedIn: null, family: "contract" }),
  entry("policy.action", "eunomia:negotiate", { includedIn: null, family: "governance" }),
  entry("policy.left_operand", "odrl:count", { kind: "number", needs: ["Usage"] }),
  // Engine piece overrides a profile's declarative flag when a package provides an evaluator.
  entry(
    "policy.left_operand",
    "eth:carbonIntensity",
    { kind: "number", needs: ["Request"] },
    "carbon-meter@0.1.0",
  ),
  entry("policy.operator", "odrl:eq", { accepts: ["number", "concept", "bool"] }),
  entry("policy.operator", "odrl:lt", { accepts: ["number"] }),
  entry("policy.operator", "odrl:isA", { accepts: ["concept"] }),
  entry("policy.operator", "odrl:isAnyOf", { accepts: ["number", "concept"] }),
  entry("policy.constraint_form", "ovc:constraint", {}, "odrl-ovc@0.1.0"),
  entry("policy.vocabulary", "eunomia", {
    namespaces: { eunomia: "https://w3id.org/eunomia/v1/" },
    terms: [
      {
        key: "odrl:purpose",
        kind: "left_operand",
        enforcement: "declarative",
        valueKind: "concept",
        operators: ["odrl:eq"],
      },
      {
        key: "eunomia:federate",
        kind: "action",
        enforcement: "technical",
        label: "Federate",
      },
    ],
  }),
  entry(
    "policy.vocabulary",
    "eth",
    {
      namespaces: { eth: ETH },
      terms: [
        {
          key: "eth:trainModel",
          kind: "action",
          enforcement: "declarative",
          label: "Train a model",
          definition: "Run training on the data.",
        },
        {
          key: "eth:anonymizationLevel",
          kind: "left_operand",
          enforcement: "declarative",
          label: "Anonymisation",
          valueKind: "concept",
          operators: ["odrl:eq", "odrl:isAnyOf"],
          values: ["eth:k-anonymity", "eth:differentialPrivacy"],
        },
        {
          key: "eth:carbonIntensity",
          kind: "left_operand",
          enforcement: "declarative",
          label: "Carbon intensity",
          valueKind: "number",
          operators: ["odrl:lt"],
        },
        {
          key: "eth:k-anonymity",
          kind: "right_operand",
          enforcement: "technical",
          label: "k-anonymity",
        },
        {
          key: "eth:differentialPrivacy",
          kind: "right_operand",
          enforcement: "technical",
          label: "Differential privacy",
        },
      ],
    },
    "odrl-ethics@0.1.0",
  ),
]);

describe("PolicyVocabulary", () => {
  it("reads any spelling of a term as its registry key and expands package IRIs", () => {
    assert.equal(PolicyVocabulary.key("count"), "odrl:count");
    assert.equal(PolicyVocabulary.key("http://www.w3.org/ns/odrl/2/count"), "odrl:count");
    assert.equal(
      PolicyVocabulary.key("https://w3id.org/eunomia/v1/participant"),
      "eunomia:participant",
    );
    assert.equal(PolicyVocabulary.key(`${OVC}constraint`), "ovc:constraint");
    assert.equal(PolicyVocabulary.iri("ovc:constraint"), `${OVC}constraint`);
    assert.equal(PolicyVocabulary.key(`${ETH}trainModel`), "eth:trainModel");
    assert.equal(PolicyVocabulary.iri("eth:trainModel"), `${ETH}trainModel`);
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
      ["eq", "isAnyOf", "lt"],
    );
    assert.deepEqual(
      vocabulary.operatorsFor("eunomia:participant").map((t) => t.value),
      ["eq", "isA", "isAnyOf"],
    );
  });

  it("lets governance measure only what is known before there is an offer", () => {
    assert.equal(vocabulary.governs("eunomia:participant"), true);
    assert.equal(vocabulary.governs("odrl:count"), false);
    assert.equal(vocabulary.governs("ovc:credentialSubjectType"), false);
    assert.equal(withPackages.governs("eth:anonymizationLevel"), false);
  });

  it("does not know left operands the engine does not measure unless declarative", () => {
    assert.equal(vocabulary.leftOperand("odrl:spatial"), undefined);
    assert.equal(PolicyVocabulary.knows(vocabulary.leftOperands, "purpose"), false);
    assert.equal(PolicyVocabulary.knows(vocabulary.leftOperands, "odrl:count"), true);
    assert.equal(withPackages.action("eunomia:federate"), undefined);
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

  it("separates declarative commitments from checked terms and writes package terms as full IRIs", () => {
    assert.equal(vocabulary.hasOvc, false);
    assert.equal(withPackages.hasOvc, true);

    assert.deepEqual(
      withPackages.actionsFor("offer").map((t) => t.key),
      ["odrl:use"],
    );
    assert.deepEqual(
      withPackages
        .actionsFor("commitment")
        .map((t) => [t.key, t.value, PolicyVocabulary.display(t)]),
      [
        ["eth:trainModel", `${ETH}trainModel`, "Train a model"],
        ["odrl:use", "use", "use"],
      ],
    );

    // `eth:carbonIntensity` has a registered piece, so it is technical rather than a commitment.
    assert.equal(withPackages.isDeclarative("eth:carbonIntensity"), false);
    assert.equal(withPackages.isDeclarative(`${ETH}trainModel`), true);
    assert.equal(withPackages.isDeclarative(`${ETH}anonymizationLevel`), true);
    assert.equal(withPackages.isDeclarative("purpose"), true);

    assert.deepEqual(
      withPackages.leftOperandsFor("decided").map((t) => t.key),
      ["eth:carbonIntensity", "odrl:count"],
    );
    assert.deepEqual(
      withPackages.leftOperandsFor("commitment").map((t) => t.key),
      ["eth:anonymizationLevel", "eth:carbonIntensity", "odrl:count", "odrl:purpose"],
    );

    // Profile operator restrictions and proposed right-operand options are preserved.
    assert.deepEqual(
      withPackages.operatorsFor(`${ETH}anonymizationLevel`).map((t) => t.value),
      ["eq", "isAnyOf"],
    );
    const anon = withPackages.leftOperand("eth:anonymizationLevel");
    assert.deepEqual(
      anon?.values?.map((v) => [v.value, v.label]),
      [
        [`${ETH}k-anonymity`, "k-anonymity"],
        [`${ETH}differentialPrivacy`, "Differential privacy"],
      ],
    );
    assert.equal(withPackages.labelOf(`${ETH}k-anonymity`), "k-anonymity");
  });
});
