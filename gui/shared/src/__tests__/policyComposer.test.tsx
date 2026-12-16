import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { renderToStaticMarkup } from "react-dom/server";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { PolicyTreeOps } from "shared/src/components/policy/builder/policyTree";
import { PolicyBuilder } from "shared/src/components/policy/builder/PolicyBuilder";
import { PolicyComposer } from "shared/src/components/policy/PolicyComposer";
import { PolicyTemplateApi } from "shared/src/data/policyTemplateApi";
import type { PolicyTemplateDto } from "shared/src/data/orval/model";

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

describe("PolicyComposer tree, PolicyTemplateApi & PolicyBuilder", () => {
  it("enforces drop-zone refusals and composes offer parts with joined constraints", () => {
    let tree = PolicyTreeOps.empty();
    assert.deepEqual(PolicyTreeOps.problems(tree, "offer"), [
      "Drop a rule or a policy on the canvas.",
    ]);

    const rule = PolicyTreeOps.block("rule");
    const atomic = PolicyTreeOps.block("atomic");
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

  it("round-trips template content through PolicyTreeOps.parse with exposed parameters", () => {
    const library = new Map<string, PolicyTemplateDto>([
      ["eu-spatial@1.0.0", sampleConstraintTpl],
      ["base-read@2.0.0", samplePolicyTpl],
    ]);
    const rawContent = {
      "@include": [{ "@ref": "base-read@2.0.0", with: { $purpose: "$allowedPurpose" } }],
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
    };

    const parsed = PolicyTreeOps.parse(rawContent, "policy", library);
    assert.deepEqual(PolicyTreeOps.problems(parsed, "policy"), []);
    assert.deepEqual(Object.keys(PolicyTreeOps.parameters(parsed)), ["$allowedPurpose"]);
    assert.deepEqual(PolicyTreeOps.content(parsed, "policy"), rawContent);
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

  it("renders PolicyBuilder canvas and PolicyComposer dialog markup with library pieces", () => {
    const rule = PolicyTreeOps.block("rule");
    let tree = PolicyTreeOps.empty();
    tree = PolicyTreeOps.insert(tree, { kind: "lane", list: "permission" }, rule);
    tree = PolicyTreeOps.insert(
      tree,
      { kind: "constraints", owner: rule.id },
      PolicyTreeOps.ref(sampleConstraintTpl),
    );
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const html = renderToStaticMarkup(
      <QueryClientProvider client={qc}>
        <PolicyBuilder
          mode="offer"
          tree={tree}
          onChange={() => {}}
          templates={[sampleConstraintTpl, samplePolicyTpl]}
        />
      </QueryClientProvider>,
    );
    assert.ok(html.includes("EU Member State"));
    assert.ok(html.includes("Base Read Policy"));
    assert.ok(html.includes("Permissions"));

    const composerHtml = renderToStaticMarkup(
      <QueryClientProvider client={qc}>
        <PolicyComposer open={false} onOpenChange={() => {}} onSubmit={() => {}} />
      </QueryClientProvider>,
    );
    assert.equal(typeof composerHtml, "string");
  });
});
