// The governance form and its ODRL: one rule per alternative, and flat policies read back.
import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { GovernanceDocument, type GovernanceForm } from "shared/src/data/governanceDocument";

const LAB = "did:web:lab";
const UPM = "did:web:upm";
const MEMBER = "gx:LegalParticipant";
const ISO = "eunomia:Iso27001";
const ENS = "eunomia:ENS";

const everyone = { kind: "everyone" } as const;
const nobody: GovernanceForm = { see: [], negotiate: [] };

const eq = (type: unknown) => ({
  leftOperand: "eunomia:credentialType",
  operator: "eq",
  rightOperand: type,
});
const anyOf = (leftOperand: string, rightOperand: unknown[]) => ({
  leftOperand,
  operator: "isAnyOf",
  rightOperand,
});

/** Members see it; those certified too negotiate it; the lab negotiates it as an exception. */
const AGREED = {
  permission: [
    { action: "eunomia:discover", constraint: [eq(MEMBER)] },
    {
      action: "eunomia:negotiate",
      constraint: [eq(MEMBER), anyOf("eunomia:credentialType", [ISO, ENS])],
    },
    { action: "eunomia:negotiate", constraint: [anyOf("eunomia:participant", [{ "@id": LAB }])] },
  ],
};
const AGREED_FORM: GovernanceForm = {
  see: [{ kind: "credentials", all: [MEMBER], any: [] }],
  negotiate: [
    { kind: "credentials", all: [MEMBER], any: [ISO, ENS] },
    { kind: "participants", participants: [LAB] },
  ],
};

const reads = (rule: Record<string, unknown>) =>
  GovernanceDocument.read({ permission: [{ action: "eunomia:negotiate", ...rule }] })?.negotiate;

describe("GovernanceDocument", () => {
  it("writes one rule per alternative", () => {
    assert.deepEqual(GovernanceDocument.write(AGREED_FORM), AGREED);
  });

  it("reads the same policy back", () => {
    assert.deepEqual(GovernanceDocument.read(AGREED), AGREED_FORM);
  });

  it("writes everyone as a rule without conditions, and nobody as no rule", () => {
    assert.deepEqual(GovernanceDocument.write(GovernanceDocument.OPEN), {
      permission: [{ action: "eunomia:negotiate" }],
    });
    assert.deepEqual(GovernanceDocument.write(nobody), { permission: [] });
    assert.deepEqual(GovernanceDocument.read({ permission: [] }), nobody);
  });

  it("reads terms however JSON-LD writes them", () => {
    const read = GovernanceDocument.read({
      permission: {
        action: { "@id": "https://w3id.org/eunomia/v1/negotiate" },
        constraint: {
          leftOperand: "https://w3id.org/eunomia/v1/credentialType",
          operator: { "@id": "odrl:eq" },
          rightOperand: { "@id": MEMBER },
        },
      },
    });
    assert.deepEqual(read?.negotiate, [{ kind: "credentials", all: [MEMBER], any: [] }]);
  });

  it("reads isAllOf as every credential, and a single participant", () => {
    assert.deepEqual(
      reads({
        constraint: [
          { leftOperand: "eunomia:credentialType", operator: "isAllOf", rightOperand: [ISO, ENS] },
        ],
      }),
      [{ kind: "credentials", all: [ISO, ENS], any: [] }],
    );
    assert.deepEqual(
      reads({
        constraint: [{ leftOperand: "eunomia:participant", operator: "eq", rightOperand: UPM }],
      }),
      [{ kind: "participants", participants: [UPM] }],
    );
  });

  it("leaves to JSON what is not flat", () => {
    const participant = anyOf("eunomia:participant", [LAB]);
    const notFlat: Record<string, Record<string, unknown>> = {
      logical: { constraint: [{ or: [eq(MEMBER), eq(ISO)] }] },
      mixed: { constraint: [eq(MEMBER), participant] },
      "two any": {
        constraint: [
          anyOf("eunomia:credentialType", [ISO]),
          anyOf("eunomia:credentialType", [ENS]),
        ],
      },
      "ruled out": { constraint: [{ ...eq(MEMBER), operator: "neq" }] },
      "other term": { constraint: [{ ...eq(MEMBER), leftOperand: "dateTime" }] },
      refined: { action: { "rdf:value": "eunomia:negotiate", refinement: [eq(MEMBER)] } },
      duty: { duty: [{ action: "odrl:inform" }] },
    };
    for (const [name, rule] of Object.entries(notFlat)) {
      assert.equal(reads(rule), undefined, name);
    }
    assert.equal(GovernanceDocument.read({ prohibition: [{ action: "eunomia:discover" }] }), null);
    assert.equal(GovernanceDocument.read({ permission: [{ action: "odrl:use" }] }), null);
  });

  it("finds alternatives that name nothing", () => {
    assert.equal(GovernanceDocument.incomplete({ kind: "credentials", all: [], any: [] }), true);
    assert.equal(
      GovernanceDocument.incomplete({ kind: "credentials", all: [], any: [ISO] }),
      false,
    );
    assert.equal(GovernanceDocument.incomplete({ kind: "participants", participants: [] }), true);
    assert.equal(GovernanceDocument.incomplete(everyone), false);
  });

  it("lists the credentials it names once each", () => {
    assert.deepEqual(GovernanceDocument.credentials(AGREED_FORM), [ENS, ISO, MEMBER]);
  });

  it("sums up the result in words", () => {
    assert.equal(
      GovernanceDocument.summary(AGREED_FORM),
      `Negotiated by holders of ${MEMBER} and one of ${ISO} or ${ENS}, or ${LAB}; ` +
        `seen by holders of ${MEMBER}. To anyone else it does not exist.`,
    );
    assert.equal(
      GovernanceDocument.summary(GovernanceDocument.OPEN),
      "Every participant sees it and may negotiate it.",
    );
    assert.equal(
      GovernanceDocument.summary({ see: [everyone], negotiate: [] }),
      "Nobody may negotiate it; every participant sees it.",
    );
    assert.equal(GovernanceDocument.summary(nobody), "Nobody sees it or may negotiate it.");
    assert.equal(
      GovernanceDocument.summary({
        see: [{ kind: "credentials", all: [], any: [] }],
        negotiate: [{ kind: "participants", participants: [LAB] }],
      }),
      `Negotiated by ${LAB}. To anyone else it does not exist.`,
    );
  });
});
