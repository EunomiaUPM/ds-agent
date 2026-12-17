// Governance on the policy canvas: one rule per alternative, library pieces and OVC claims read
// back from the flat policy the agent stores, and what it grants in a sentence.
import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  OVC_CONSTRAINT,
  OVC_LEFT_OPERAND,
  OVC_SUBJECT_TYPE,
  PolicyTreeOps,
  type PolicyTree,
} from "shared/src/components/policy/builder/policyTree";
import type { PolicyTemplateDto } from "shared/src/data/orval/model";
import { GovernanceDocument } from "shared/src/data/governanceDocument";

const LAB = "did:web:lab";
const UPM = "did:web:upm";
const MEMBER = "gx:LegalParticipant";
const ISO = "eunomia:Iso27001";
const ENS = "eunomia:ENS";
const ETH = "https://w3id.org/hegel-odrl/ns/ethics/";

const piece = (
  id: string,
  content: Record<string, unknown>,
  parameter: string,
  dataType: "iri" | "list" | "integer",
) =>
  ({
    id,
    version: "1.0",
    kind: "constraint",
    title: id,
    parameters: { [parameter]: { dataType } },
    content: { ...content, rightOperand: parameter },
  }) as unknown as PolicyTemplateDto;

const LIBRARY = [
  piece(
    "credential-any-of",
    { leftOperand: "eunomia:credentialType", operator: "isAnyOf" },
    "$types",
    "list",
  ),
  piece(
    "credential-type",
    { leftOperand: "eunomia:credentialType", operator: "eq" },
    "$type",
    "iri",
  ),
  piece(
    "participant-allowlist",
    { leftOperand: "eunomia:participant", operator: "isAnyOf" },
    "$participants",
    "list",
  ),
  piece("max-transfers", { leftOperand: "odrl:count", operator: "lt" }, "$count", "integer"),
];

const eq = (type: unknown) => ({
  leftOperand: "eunomia:credentialType",
  operator: "eq",
  rightOperand: type,
});
const anyOf = (leftOperand: string, rightOperand: unknown) => ({
  leftOperand,
  operator: "isAnyOf",
  rightOperand,
});
const rule = (action: string, ...constraint: unknown[]) => ({
  action: `eunomia:${action}`,
  ...(constraint.length > 0 && { constraint }),
});

/** Members see it; those certified too negotiate it; the lab negotiates it as an exception. */
const AGREED = {
  permission: [
    rule("discover", eq(MEMBER)),
    rule("negotiate", eq(MEMBER), anyOf("eunomia:credentialType", [ISO, ENS])),
    rule("negotiate", anyOf("eunomia:participant", [{ "@id": LAB }])),
  ],
};

const read = (...permission: unknown[]) => GovernanceDocument.read({ permission }, LIBRARY);
const summary = (...permission: unknown[]) =>
  GovernanceDocument.summary(read(...permission) as PolicyTree);
/** The pieces of every rule, each with its values. */
const pieces = (tree: PolicyTree | null) =>
  tree?.permission.map((r) =>
    r.type === "rule"
      ? r.constraints.map((c) => c.type === "ref" && [c.reference, Object.values(c.values)[0]])
      : r,
  );

describe("GovernanceDocument", () => {
  it("reads a stored policy as library pieces, one rule per alternative", () => {
    assert.deepEqual(pieces(GovernanceDocument.read(AGREED, LIBRARY)), [
      [["credential-type@1.0", MEMBER]],
      [
        ["credential-type@1.0", MEMBER],
        ["credential-any-of@1.0", [ISO, ENS]],
      ],
      [["participant-allowlist@1.0", [LAB]]],
    ]);
  });

  it("sends the canvas to the agent without groups", () => {
    const tree = GovernanceDocument.read(AGREED, LIBRARY) as PolicyTree;
    assert.deepEqual(PolicyTreeOps.problems(tree, "governance"), []);
    const [part, ...rest] = PolicyTreeOps.parts(tree, "governance");
    assert.equal(rest.length, 0);
    assert.deepEqual((part as { permission: unknown[] }).permission[0], {
      action: "eunomia:discover",
      constraint: [{ "@ref": "credential-type@1.0", with: { $type: MEMBER } }],
    });
    assert.doesNotMatch(JSON.stringify(part), /"(and|or|xone)"/);
  });

  it("starts open, and stores no rule for nobody", () => {
    const open = GovernanceDocument.open();
    assert.deepEqual(PolicyTreeOps.content(open, "governance"), {
      permission: [{ action: "eunomia:negotiate" }],
    });
    assert.deepEqual(GovernanceDocument.write(), { permission: [] });
    assert.deepEqual(GovernanceDocument.write({ "@type": "Set", permission: [1] }), {
      permission: [1],
    });
  });

  it("reads terms however JSON-LD writes them", () => {
    const tree = GovernanceDocument.read(
      {
        permission: {
          action: { "@id": "https://w3id.org/eunomia/v1/negotiate" },
          constraint: {
            leftOperand: "https://w3id.org/eunomia/v1/credentialType",
            operator: { "@id": "odrl:eq" },
            rightOperand: { "@id": MEMBER },
          },
        },
      },
      LIBRARY,
    );
    assert.deepEqual(pieces(tree), [[["credential-type@1.0", MEMBER]]]);
  });

  it("reads a single participant as a list of one", () => {
    const one = { leftOperand: "eunomia:participant", operator: "eq", rightOperand: LAB };
    assert.deepEqual(pieces(read(rule("negotiate", one))), [
      [["participant-allowlist@1.0", [LAB]]],
    ]);
  });

  it("reads OVC claim constraints on governance rules and refuses obligations", () => {
    const ovcClaim = {
      [OVC_LEFT_OPERAND]: "$.credentialSubject.gx:legalAddress.gx:countrySubdivisionCode",
      [OVC_SUBJECT_TYPE]: "gx:Issuer",
      operator: "eq",
      rightOperand: "ES-MD",
    };
    const withOvc = GovernanceDocument.read(
      {
        permission: [{ action: "eunomia:negotiate", [OVC_CONSTRAINT]: [ovcClaim] }],
      },
      LIBRARY,
    );
    assert.ok(withOvc);
    assert.equal(
      GovernanceDocument.summary(withOvc),
      "Negotiated by holders of gx:Issuer ($.credentialSubject.gx:legalAddress.gx:countrySubdivisionCode). To anyone else it does not exist.",
    );
    assert.deepEqual(PolicyTreeOps.content(withOvc, "governance"), {
      permission: [{ action: "eunomia:negotiate", [OVC_CONSTRAINT]: [ovcClaim] }],
    });
    assert.equal(
      GovernanceDocument.read({ obligation: [{ action: `${ETH}publishModelCard` }] }, LIBRARY),
      null,
    );
  });

  it("leaves what no piece says to the JSON editor", () => {
    const grouped = { and: [eq(MEMBER)] };
    const unknown = { leftOperand: "eunomia:dataspace", operator: "eq", rightOperand: "x" };
    assert.equal(read(rule("negotiate", grouped)), null);
    assert.equal(read(rule("negotiate", unknown)), null);
    assert.equal(read({ action: "odrl:use" }), null);
    assert.equal(read({ ...rule("negotiate"), duty: [] }), null);
    assert.equal(GovernanceDocument.read({ prohibition: [rule("negotiate")] }, LIBRARY), null);
  });

  it("makes a condition or OVC claim dropped on a lane an alternative of its own", () => {
    const lane = { kind: "lane", list: "permission", action: GovernanceDocument.SEE } as const;
    const condition = PolicyTreeOps.ref(LIBRARY[1]);
    const claim = PolicyTreeOps.block("claim");
    assert.equal(PolicyTreeOps.refusal(lane, condition), undefined);
    assert.equal(PolicyTreeOps.refusal(lane, claim), undefined);
    assert.ok(PolicyTreeOps.refusal(lane, PolicyTreeOps.block("atomic")));
    assert.ok(PolicyTreeOps.refusal(lane, PolicyTreeOps.block("commitment")));
    const tree = PolicyTreeOps.insert(PolicyTreeOps.empty(), lane, condition);
    const [made] = GovernanceDocument.rules(tree, GovernanceDocument.SEE);
    assert.deepEqual(made.constraints, [condition]);
  });

  it("gives a rule moved between lanes the capability of the new one", () => {
    const [moved] = GovernanceDocument.open().permission;
    const lane = { kind: "lane", list: "permission", action: GovernanceDocument.SEE } as const;
    const tree = PolicyTreeOps.insert(PolicyTreeOps.empty(), lane, moved);
    assert.equal(GovernanceDocument.rules(tree, GovernanceDocument.SEE).length, 1);
  });

  it("collects the credential types any document names, including OVC claims", () => {
    const ovcDoc = {
      permission: [
        {
          action: "use",
          [OVC_CONSTRAINT]: [{ [OVC_SUBJECT_TYPE]: "gx:ServiceOffering" }],
          "ovc:constraint": [{ "ovc:credentialSubjectType": "$param" }],
        },
      ],
    };
    assert.deepEqual(GovernanceDocument.credentialTypes([AGREED, ovcDoc, { data: eq("$type") }]), [
      ENS,
      ISO,
      MEMBER,
      "gx:ServiceOffering",
    ]);
  });

  it("says what it grants", () => {
    assert.equal(
      GovernanceDocument.summary(GovernanceDocument.open()),
      "Every participant sees it and may negotiate it.",
    );
    assert.equal(summary(), "Nobody sees it or may negotiate it.");
    assert.equal(
      summary(...AGREED.permission),
      `Negotiated by holders of ${MEMBER} and one of ${ISO} or ${ENS}, or ${LAB}; ` +
        `seen by holders of ${MEMBER}. To anyone else it does not exist.`,
    );
    assert.equal(
      summary(rule("discover"), rule("negotiate", anyOf("eunomia:participant", [LAB, UPM]))),
      `Negotiated by ${LAB} or ${UPM}; every participant sees it.`,
    );
    assert.equal(
      summary(rule("negotiate", anyOf("eunomia:participant", [LAB]), eq(MEMBER))),
      `Negotiated by ${LAB} holding ${MEMBER}. To anyone else it does not exist.`,
    );
  });
});

describe("Clauses on the canvas", () => {
  const ovcClaim = {
    [OVC_LEFT_OPERAND]: "$.credentialSubject.id",
    [OVC_SUBJECT_TYPE]: MEMBER,
    operator: "eq",
    rightOperand: LAB,
  };
  const clauses = {
    constraint: [
      { leftOperand: "count", operator: "lt", rightOperand: "10" },
      { leftOperand: "purpose", operator: "isAnyOf", rightOperand: ["a", "b"] },
    ],
    [OVC_CONSTRAINT]: [ovcClaim],
    "https://example.org/pkg#custom": [{ "@value": "kept" }],
    prohibition: [{ action: "sell", "https://example.org/pkg#ruleNote": "kept" }],
    obligation: [{ action: `${ETH}publishModelCard` }],
  };

  it("reads them back as pieces, OVC claims, commitments and preserved package members", () => {
    const tree = PolicyTreeOps.readClauses(clauses, LIBRARY);
    assert.deepEqual(
      tree.constraints.map((c) => c.type),
      ["ref", "atomic", "claim"],
    );
    const content = PolicyTreeOps.content(tree, "clauses");
    assert.deepEqual(content, {
      permission: [
        {
          "https://example.org/pkg#custom": [{ "@value": "kept" }],
          action: "use",
          constraint: [
            { "@ref": "max-transfers@1.0", with: { $count: 10 } },
            clauses.constraint[1],
          ],
          [OVC_CONSTRAINT]: [ovcClaim],
        },
      ],
      prohibition: clauses.prohibition,
      obligation: clauses.obligation,
    });
  });

  it("stores obligations and package members, without the carrier permission", () => {
    const { constraint, prohibition, obligation } = clauses;
    assert.deepEqual(
      PolicyTreeOps.clausesOf({
        permission: [
          {
            action: "use",
            constraint,
            [OVC_CONSTRAINT]: [ovcClaim],
            "https://example.org/pkg#custom": [{ "@value": "kept" }],
          },
        ],
        prohibition,
        obligation,
      }),
      clauses,
    );
    assert.deepEqual(PolicyTreeOps.clausesOf({ permission: [{ action: "use" }] }), {});
  });

  it("needs a condition, a prohibition or a commitment", () => {
    assert.equal(PolicyTreeOps.problems(PolicyTreeOps.empty(), "clauses").length, 1);
  });
});
