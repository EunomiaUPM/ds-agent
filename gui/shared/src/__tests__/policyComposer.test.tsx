import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { renderToStaticMarkup } from "react-dom/server";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
  OVC_CONSTRAINT,
  OVC_LEFT_OPERAND,
  OVC_SUBJECT_TYPE,
  PolicyTreeOps,
} from "shared/src/components/policy/builder/policyTree";
import { PolicyBuilder } from "shared/src/components/policy/builder/PolicyBuilder";
import { PolicyComposer } from "shared/src/components/policy/PolicyComposer";
import { OdrlRulesView } from "shared/src/components/policy/OdrlRulesView";
import { ClausesView } from "shared/src/components/policy/ClausesView";
import { TemplateContentView } from "shared/src/components/policy/TemplateContentView";
import { PolicyTemplateApi } from "shared/src/data/policyTemplateApi";
import { PolicyVocabulary } from "shared/src/data/policyVocabulary";
import type { ExtensionEntry, PolicyTemplateDto } from "shared/src/data/orval/model";

const ETH = "https://w3id.org/hegel-odrl/ns/ethics/";

const sampleConstraintTpl: PolicyTemplateDto = {
  id: "eu-spatial",
  version: "1.0.0",
  kind: "constraint",
  visibility: "Public",
  userId: "root",
  userRole: "/admin",
  author: "root",
  title: [{ "@language": "en", "@value": "EU Member State" }],
  controlPoints: ["negotiation"],
  date: "2026-12-01T00:00:00Z",
  parameters: {
    $country: { dataType: "string", defaultValue: "ES" },
  },
  content: {
    leftOperand: "spatial",
    operator: "eq",
    rightOperand: "$country",
  },
};

const samplePolicyTpl: PolicyTemplateDto = {
  id: "base-read",
  version: "2.0.0",
  kind: "policy",
  visibility: "Public",
  userId: "root",
  userRole: "/admin",
  author: "root",
  title: "Base Read Policy",
  controlPoints: ["catalog", "transfer"],
  date: "2026-12-05T00:00:00Z",
  parameters: {
    $purpose: { dataType: "string" },
  },
  content: {
    permission: [{ action: "use" }],
  },
};

const testVocabulary = new PolicyVocabulary([
  {
    point: "policy.action",
    key: "odrl:use",
    origin: "core",
    modality: "native",
    description: "use",
    details: { family: "contract" },
  },
  {
    point: "policy.operator",
    key: "odrl:eq",
    origin: "core",
    modality: "native",
    description: "eq",
    details: { accepts: ["concept", "text", "number"] },
  },
  {
    point: "policy.constraint_form",
    key: "ovc:constraint",
    origin: "odrl-ovc@0.1.0",
    modality: "native",
    description: "OVC claim",
  },
  {
    point: "policy.vocabulary",
    key: "eth",
    origin: "odrl-ethics@0.1.0",
    modality: "native",
    description: "Ethics",
    details: {
      namespaces: { eth: ETH },
      terms: [
        {
          key: "eth:publishModelCard",
          kind: "action",
          enforcement: "declarative",
          label: "Publish a model card",
        },
        {
          key: "eth:humanOversight",
          kind: "left_operand",
          enforcement: "declarative",
          label: "Human oversight",
          valueKind: "concept",
          operators: ["odrl:eq"],
          values: ["eth:humanInTheLoop"],
        },
        {
          key: "eth:humanInTheLoop",
          kind: "right_operand",
          enforcement: "technical",
          label: "A person takes each decision",
        },
      ],
    },
  },
] as ExtensionEntry[]);

describe("PolicyComposer tree, PolicyTemplateApi & PolicyBuilder", () => {
  it("enforces drop-zone refusals and composes offer parts with joined constraints", () => {
    let tree = PolicyTreeOps.empty();
    assert.deepEqual(PolicyTreeOps.problems(tree, "offer"), [
      "Drop a rule or a policy on the canvas.",
    ]);

    const rule = PolicyTreeOps.block("rule");
    const atomic = PolicyTreeOps.block("atomic");
    const claim = PolicyTreeOps.block("claim");
    const commitment = PolicyTreeOps.block("commitment");
    const logical = PolicyTreeOps.block("and");
    const constraintRef = PolicyTreeOps.ref(sampleConstraintTpl);
    const policyRef = PolicyTreeOps.ref(samplePolicyTpl);

    // Refusal rules
    assert.ok(PolicyTreeOps.refusal({ kind: "include" }, constraintRef));
    assert.equal(PolicyTreeOps.refusal({ kind: "include" }, policyRef), undefined);
    assert.ok(PolicyTreeOps.refusal({ kind: "joins", list: "permission" }, policyRef));
    assert.equal(
      PolicyTreeOps.refusal({ kind: "joins", list: "permission" }, constraintRef),
      undefined,
    );
    assert.ok(PolicyTreeOps.refusal({ kind: "lane", list: "permission" }, atomic));
    assert.equal(PolicyTreeOps.refusal({ kind: "lane", list: "permission" }, rule), undefined);

    // Commitments cannot go in permissions; claims cannot go in groups or constraint templates.
    assert.ok(PolicyTreeOps.refusal({ kind: "lane", list: "permission" }, commitment));
    assert.equal(
      PolicyTreeOps.refusal({ kind: "lane", list: "obligation" }, commitment),
      undefined,
    );
    assert.ok(
      PolicyTreeOps.refusal({ kind: "constraints", owner: logical.id, group: true }, claim),
    );
    assert.ok(PolicyTreeOps.refusal({ kind: "constraints" }, claim, { mode: "constraint" }));
    assert.equal(
      PolicyTreeOps.refusal({ kind: "constraints" }, claim, { mode: "clauses" }),
      undefined,
    );

    // Insert rule + atomic condition + joined constraint
    tree = PolicyTreeOps.insert(tree, { kind: "lane", list: "permission" }, rule);
    tree = PolicyTreeOps.insert(tree, { kind: "constraints", owner: rule.id }, atomic);
    assert.ok(
      PolicyTreeOps.problems(tree, "offer").includes("Complete or remove the empty conditions."),
    );

    tree = PolicyTreeOps.update(tree, atomic.id, (n) =>
      n.type === "atomic"
        ? { ...n, leftOperand: "purpose", operator: "eq", rightOperand: "$unbound" }
        : n,
    );
    // Offer mode forbids unresolved $placeholders, whereas policy template mode extracts them.
    assert.ok(
      PolicyTreeOps.problems(tree, "offer").includes("Replace placeholder $unbound with a value."),
    );
    assert.deepEqual(PolicyTreeOps.problems(tree, "policy"), []);
    assert.deepEqual(Object.keys(PolicyTreeOps.parameters(tree)), ["$unbound"]);

    // Bind concrete value for offer mode and attach a join constraint to permission list.
    tree = PolicyTreeOps.update(tree, atomic.id, (n) =>
      n.type === "atomic" ? { ...n, rightOperand: "research" } : n,
    );
    tree = PolicyTreeOps.insert(tree, { kind: "joins", list: "permission" }, constraintRef);
    assert.deepEqual(PolicyTreeOps.problems(tree, "offer"), []);

    const parts = PolicyTreeOps.parts(tree);
    assert.equal(parts.length, 2);
    assert.deepEqual(parts[1], {
      "@ref": "eu-spatial@1.0.0",
      with: { $country: "ES" },
      into: "permission",
    });
  });

  it("round-trips template content with OVC claims, obligations and unknown rule members", () => {
    const library = new Map<string, PolicyTemplateDto>([
      ["eu-spatial@1.0.0", sampleConstraintTpl],
      ["base-read@2.0.0", samplePolicyTpl],
    ]);
    const rawContent = {
      "@include": [{ "@ref": "base-read@2.0.0", with: { $purpose: "$allowedPurpose" } }],
      permission: [
        {
          assignee: { "https://w3id.org/gaia-x/ovc/1/refinement": [{ "@value": "kept" }] },
          action: "use",
          [OVC_CONSTRAINT]: [
            {
              [OVC_LEFT_OPERAND]: "$$.credentialSubject.region",
              [OVC_SUBJECT_TYPE]: "gx:LegalParticipant",
              operator: "eq",
              rightOperand: "$region",
            },
          ],
        },
      ],
      prohibition: [
        {
          action: "distribute",
          constraint: [
            {
              and: [
                { "@ref": "eu-spatial@1.0.0", with: { $country: "DE" } },
                { leftOperand: "count", operator: "gt", rightOperand: "10" },
              ],
            },
          ],
        },
      ],
      obligation: [{ action: `${ETH}publishModelCard` }],
    };

    const parsed = PolicyTreeOps.parse(rawContent, "policy", library);
    assert.deepEqual(PolicyTreeOps.problems(parsed, "policy", testVocabulary), []);
    assert.deepEqual(Object.keys(PolicyTreeOps.parameters(parsed)).sort(), [
      "$allowedPurpose",
      "$region",
    ]);
    assert.deepEqual(PolicyTreeOps.content(parsed, "policy"), rawContent);
  });

  it("requires a declarative term on obligations when vocabulary is loaded", () => {
    let tree = PolicyTreeOps.empty();
    const plainObligation = PolicyTreeOps.block("rule");
    tree = PolicyTreeOps.insert(tree, { kind: "lane", list: "obligation" }, plainObligation);
    assert.ok(
      PolicyTreeOps.problems(tree, "offer", testVocabulary).includes(
        "An obligation needs a commitment term (marked Not checked).",
      ),
    );
  });

  it("groups template versions and extracts references in PolicyTemplateApi", () => {
    const older: PolicyTemplateDto = {
      ...samplePolicyTpl,
      version: "1.0.0",
      date: "2026-11-01T00:00:00Z",
    };
    const grouped = PolicyTemplateApi.group([older, samplePolicyTpl]);
    assert.equal(grouped.length, 1);
    assert.equal(grouped[0].latest.version, "2.0.0");
    assert.equal(PolicyTemplateApi.title(sampleConstraintTpl), "EU Member State");
    assert.deepEqual(
      PolicyTemplateApi.references({
        "@include": [{ "@ref": "base-read@2.0.0" }],
        permission: [{ constraint: [{ "@ref": "eu-spatial@1.0.0" }] }],
      }),
      ["base-read@2.0.0", "eu-spatial@1.0.0"],
    );
  });

  it("renders OVC claims, commitment blocks, value dropdowns and Not checked badges", () => {
    const rule = PolicyTreeOps.block("rule");
    const claim = {
      ...PolicyTreeOps.block("claim"),
      type: "claim" as const,
      credentialType: "gx:LegalParticipant",
      path: "$.credentialSubject.region",
      operator: "eq",
      rightOperand: "ES-MD",
    };
    const commitment = {
      ...PolicyTreeOps.block("commitment"),
      type: "rule" as const,
      action: "use",
      constraints: [
        {
          id: "c-eth",
          type: "atomic" as const,
          leftOperand: `${ETH}humanOversight`,
          operator: "eq",
          rightOperand: `${ETH}humanInTheLoop`,
        },
      ],
    };
    let tree = PolicyTreeOps.empty();
    tree = PolicyTreeOps.insert(tree, { kind: "lane", list: "permission" }, rule);
    tree = PolicyTreeOps.insert(tree, { kind: "constraints", owner: rule.id }, claim);
    tree = PolicyTreeOps.insert(tree, { kind: "lane", list: "obligation" }, commitment);

    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const html = renderToStaticMarkup(
      <QueryClientProvider client={qc}>
        <PolicyBuilder
          mode="clauses"
          tree={tree}
          onChange={() => {}}
          templates={[sampleConstraintTpl, samplePolicyTpl]}
          vocabulary={testVocabulary}
        />
      </QueryClientProvider>,
    );
    assert.ok(html.includes("Commitments"));
    assert.ok(html.includes("Commitment"));
    assert.ok(html.includes("Credential claim"));
    assert.ok(html.includes("Not checked"));
    assert.ok(html.includes("A person takes each decision"));

    const samplePolicy = {
      permission: [
        {
          action: "use",
          [OVC_CONSTRAINT]: [
            {
              [OVC_LEFT_OPERAND]: "$.credentialSubject.region",
              [OVC_SUBJECT_TYPE]: "gx:LegalParticipant",
              operator: "eq",
              rightOperand: "ES-MD",
            },
          ],
        },
      ],
      obligation: [{ action: `${ETH}publishModelCard` }],
    };

    const rulesHtml = renderToStaticMarkup(
      <OdrlRulesView policy={samplePolicy} vocabulary={testVocabulary} />,
    );
    assert.ok(rulesHtml.includes("gx:LegalParticipant"));
    assert.ok(rulesHtml.includes("$.credentialSubject.region"));
    assert.ok(rulesHtml.includes("Publish a model card"));
    assert.ok(rulesHtml.includes("Not checked"));

    const clausesHtml = renderToStaticMarkup(
      <ClausesView
        clauses={{
          [OVC_CONSTRAINT]: samplePolicy.permission[0][OVC_CONSTRAINT],
          obligation: samplePolicy.obligation,
        }}
        vocabulary={testVocabulary}
      />,
    );
    assert.ok(clausesHtml.includes("Every permission also asks for"));
    assert.ok(clausesHtml.includes("gx:LegalParticipant"));
    assert.ok(clausesHtml.includes("Publish a model card"));
    assert.ok(clausesHtml.includes("Not checked"));

    const templateHtml = renderToStaticMarkup(
      <TemplateContentView kind="policy" content={samplePolicy} vocabulary={testVocabulary} />,
    );
    assert.ok(templateHtml.includes("gx:LegalParticipant"));
    assert.ok(templateHtml.includes("Publish a model card"));
    assert.ok(templateHtml.includes("Not checked"));

    const composerHtml = renderToStaticMarkup(
      <QueryClientProvider client={qc}>
        <PolicyComposer open={false} onOpenChange={() => {}} onSubmit={() => {}} />
      </QueryClientProvider>,
    );
    assert.equal(typeof composerHtml, "string");
  });
});
