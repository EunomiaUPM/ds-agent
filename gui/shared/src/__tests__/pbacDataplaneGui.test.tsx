import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { renderToStaticMarkup } from "react-dom/server";
import type { CompiledPolicyGroupDto } from "shared/src/data/orval/model";
import {
  CompiledPolicyGroupSection,
  extractDeclaredUsageLimit,
  summarizeCompiledPolicyGroup,
} from "shared/src/components/policy/CompiledPolicyGroupSection";
import { ConnectorTemplateModel } from "shared/src/components/connector/connectorTemplateModel";
import { ConnectorSpecView } from "shared/src/components/connector/ConnectorSpecView";
import {
  extractFlowControlSummary,
  parseTransferEventData,
} from "@/components/dataplane/utils/dataplaneState";
import { EventData } from "@/components/dataplane/EventData";
import {
  EXTENSION_POINTS,
  formatExtensionDetailValue,
  summarizeVocabularyDetails,
} from "@/routes/extensions";

function makeCompiledGroup(
  overrides: Partial<CompiledPolicyGroupDto> = {},
): CompiledPolicyGroupDto {
  return {
    groupId: "agreement:urn:uuid:agr-1",
    family: "contract",
    status: "ACTIVE",
    runtimeState: { uses: 2, usage_limit: 5 },
    version: 3,
    updatedAt: "2026-12-17T08:30:00Z",
    policies: [
      {
        seq: 0,
        sourceId: "urn:uuid:agr-1",
        engine: "eunomia-odrl/v1",
        plan: {
          id: "urn:uuid:agr-1",
          engine: "eunomia-odrl/v1",
          kind: "agreement",
          conflict: "perm",
          permissions: [{ action: "odrl:use" }],
          prohibitions: [],
          commitments: [{ kind: "prohibition", rule: { action: "eth:trainModel" } }],
          perAccess: true,
          requiredParts: ["usage", "credentials", "claims"],
          stateKeys: ["uses"],
          usageLimit: 5,
        },
      },
    ],
    ...overrides,
  };
}

describe("PBAC & Dataplane GUI additions", () => {
  it("summarizes bounded, exhausted, and unbounded compiled policy groups", () => {
    const active = summarizeCompiledPolicyGroup(makeCompiledGroup());
    assert.equal(active.hasUsageCounter, true);
    assert.equal(active.uses, 2);
    assert.equal(active.usageLimit, 5);
    assert.equal(active.remainingUses, 3);
    assert.equal(active.usagePercent, 40);
    assert.equal(active.isQuotaExhausted, false);
    assert.deepEqual(active.requiredParts, ["Usage", "Credentials", "Claims"]);
    assert.equal(active.enforcedRuleCount, 1);
    assert.equal(active.commitmentCount, 1);

    const activeHtml = renderToStaticMarkup(
      <CompiledPolicyGroupSection group={makeCompiledGroup()} />,
    );
    assert.match(activeHtml, /2 \/ 5 uses consumed/);
    assert.match(activeHtml, /1 enforced/);
    assert.match(activeHtml, /1 commitment/);

    const exhausted = summarizeCompiledPolicyGroup(
      makeCompiledGroup({
        status: "FULFILLED",
        runtimeState: { uses: 5, usage_limit: 5 },
        version: 6,
      }),
    );
    assert.equal(exhausted.isQuotaExhausted, true);
    assert.equal(exhausted.remainingUses, 0);
    assert.equal(exhausted.usagePercent, 100);

    const unboundedGroup = makeCompiledGroup({
      runtimeState: {},
      policies: [
        {
          seq: 0,
          sourceId: "urn:uuid:agr-2",
          engine: "eunomia-odrl/v1",
          plan: {
            id: "urn:uuid:agr-2",
            engine: "eunomia-odrl/v1",
            kind: "agreement",
            conflict: "perm",
            permissions: [{ action: "odrl:use" }],
            prohibitions: [],
            commitments: [],
            perAccess: false,
            requiredParts: ["peer"],
            stateKeys: [],
            usageLimit: null,
          },
        },
      ],
    });
    const unbounded = summarizeCompiledPolicyGroup(unboundedGroup);
    assert.equal(unbounded.hasUsageCounter, false);
    assert.equal(unbounded.usageLimit, undefined);
    const unboundedHtml = renderToStaticMarkup(
      <CompiledPolicyGroupSection group={unboundedGroup} />,
    );
    assert.doesNotMatch(unboundedHtml, /Dataplane delivery quota/);
    assert.match(unboundedHtml, /Static agreement check/);

    // Consumer role never renders local 0 / N counters even if a legacy group object is passed.
    const odrlWithCount = {
      permission: [
        {
          action: "use",
          constraint: [{ leftOperand: "count", operator: "lteq", rightOperand: 5 }],
        },
      ],
    };
    assert.equal(extractDeclaredUsageLimit(odrlWithCount), 5);
    assert.equal(
      extractDeclaredUsageLimit({
        permission: [
          {
            action: "use",
            constraint: [{ leftOperand: "count", operator: "lt", rightOperand: 4 }],
          },
        ],
      }),
      3,
    );
    const consumerHtml = renderToStaticMarkup(
      <CompiledPolicyGroupSection
        role="Consumer"
        group={makeCompiledGroup({ runtimeState: { uses: 0, usage_limit: 5 } })}
        agreementContent={odrlWithCount}
      />,
    );
    assert.doesNotMatch(consumerHtml, /uses consumed/);
    assert.match(consumerHtml, /Provider-enforced/);
    assert.match(consumerHtml, /Agreed cap: 5 uses/);
  });

  it("validates connector policyCacheTtlSecs bounds (0..=3600) and renders SpecView labels", () => {
    const preset = ConnectorTemplateModel.PRESETS.find((p) => p.id === "http-pull")!;

    const liveBody = ConnectorTemplateModel.withInteraction(preset.body, {
      policyCacheTtlSecs: 0,
    });
    assert.deepEqual(ConnectorTemplateModel.issues("tpl", "1.0.0", liveBody), []);

    const maxBody = ConnectorTemplateModel.withInteraction(preset.body, {
      policyCacheTtlSecs: 3600,
    });
    assert.deepEqual(ConnectorTemplateModel.issues("tpl", "1.0.0", maxBody), []);

    const tooHigh = ConnectorTemplateModel.withInteraction(preset.body, {
      policyCacheTtlSecs: 3601,
    });
    const issues = ConnectorTemplateModel.issues("tpl", "1.0.0", tooHigh);
    const ttlIssue = issues.find((i) => i.id === "policy-cache-ttl");
    assert.ok(ttlIssue?.fix);
    const fixed = ttlIssue!.fix!.apply(tooHigh);
    assert.equal(ConnectorTemplateModel.interaction(fixed).policyCacheTtlSecs, undefined);
    assert.deepEqual(ConnectorTemplateModel.issues("tpl", "1.0.0", fixed), []);

    const liveHtml = renderToStaticMarkup(
      <ConnectorSpecView
        interaction={liveBody.interaction}
        authentication={liveBody.authentication}
      />,
    );
    assert.match(liveHtml, /0s \(live/);

    const customHtml = renderToStaticMarkup(
      <ConnectorSpecView
        interaction={
          ConnectorTemplateModel.withInteraction(preset.body, { policyCacheTtlSecs: 45 })
            .interaction
        }
        authentication={preset.body.authentication}
      />,
    );
    assert.match(customHtml, /45s \(override\)/);
  });

  it("extracts policyCacheTtlSecs from dataplane flowControl delivery_policy", () => {
    const camel = extractFlowControlSummary({
      deliveryPolicy: { lifetime: "FINITE", maxRetries: 0, policyCacheTtlSecs: 0 },
      auth: { type: "NO_AUTH" },
    });
    assert.equal(camel.lifetime, "FINITE");
    assert.equal(camel.maxRetries, 0);
    assert.equal(camel.policyCacheTtlSecs, 0);

    const snake = extractFlowControlSummary({
      delivery_policy: { lifetime: "INFINITE", max_retries: 4, policy_cache_ttl_secs: 25 },
    });
    assert.equal(snake.policyCacheTtlSecs, 25);
  });

  it("includes constraint_form and vocabulary extension points and avoids [object Object]", () => {
    const pointKeys = EXTENSION_POINTS.map((p) => p.value);
    assert.ok(pointKeys.includes("policy.constraint_form"));
    assert.ok(pointKeys.includes("policy.vocabulary"));

    const vocab = summarizeVocabularyDetails({
      namespaces: { eth: "https://w3c.github.io/odrl/profile-dataspaces/" },
      terms: [
        { key: "eth:trainModel", kind: "action", enforcement: "declarative" },
        { key: "eth:purpose", kind: "left_operand", enforcement: "declarative" },
        { key: "eunomia:participant", kind: "left_operand", enforcement: "technical" },
      ],
    });
    assert.deepEqual(vocab.namespaces, [["eth", "https://w3c.github.io/odrl/profile-dataspaces/"]]);
    assert.equal(vocab.counts.declarative, 2);
    assert.equal(vocab.counts.technical, 1);
    assert.equal(vocab.counts.actions, 1);
    assert.equal(vocab.counts.leftOperands, 2);

    const formatted = formatExtensionDetailValue({ eth: "https://example.org/" });
    assert.doesNotMatch(formatted, /\[object Object\]/);
    assert.match(formatted, /eth → https:\/\/example\.org\//);
  });

  it("parses and renders semantic dataplane error fields in Consumer/Provider TransferEvents", () => {
    const parsed = parseTransferEventData({
      role: "Consumer",
      mode: "Pull",
      method: "GET",
      status: 410,
      code: "POLICY_QUOTA_EXHAUSTED",
      category: "policy",
      origin: "provider_dataplane",
      reason: "[code=POLICY_QUOTA_EXHAUSTED] Agreement usage quota has been exhausted.",
      retryable: false,
      target: "http://127.0.0.1:1200/api/v1/dataplane/data/urn:uuid:1",
    });
    assert.equal(parsed.code, "POLICY_QUOTA_EXHAUSTED");
    assert.equal(parsed.category, "policy");
    assert.equal(parsed.retryable, false);
    assert.equal(parsed.reason, "Agreement usage quota has been exhausted.");

    const html = renderToStaticMarkup(
      <EventData
        data={{
          role: "Consumer",
          mode: "Pull",
          method: "GET",
          status: 410,
          code: "POLICY_QUOTA_EXHAUSTED",
          category: "policy",
          reason: "[code=POLICY_QUOTA_EXHAUSTED] Agreement usage quota has been exhausted.",
          retryable: false,
        }}
      />,
    );
    assert.match(html, /POLICY_QUOTA_EXHAUSTED/);
    assert.match(html, /non-retryable/);
    assert.match(html, /Agreement usage quota has been exhausted\./);
    assert.doesNotMatch(html, /\[code=POLICY_QUOTA_EXHAUSTED\]/);
  });
});
