import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { renderToStaticMarkup } from "react-dom/server";
import {
  ConnectorTemplateModel,
  validateParameterDefaultValue,
} from "shared/src/components/connector/connectorTemplateModel";
import { ConnectorTemplateBuilder } from "shared/src/components/connector/ConnectorTemplateBuilder";

describe("ConnectorTemplateModel & ConnectorTemplateBuilder", () => {
  it("validates parameter default values across all backend ParamTypes", () => {
    assert.equal(validateParameterDefaultValue("STRING", ""), null);
    assert.equal(validateParameterDefaultValue("INT", "42"), null);
    assert.equal(validateParameterDefaultValue("INT", "-9223372036854775808"), null);
    assert.match(validateParameterDefaultValue("INT", "9223372036854775808") ?? "", /64-bit/);
    assert.match(validateParameterDefaultValue("INT", "3.14") ?? "", /integer/);
    assert.match(validateParameterDefaultValue("INT", "   ") ?? "", /cannot be blank/);

    assert.equal(validateParameterDefaultValue("BOOLEAN", "true"), null);
    assert.equal(validateParameterDefaultValue("BOOLEAN", "FALSE"), null);
    assert.match(validateParameterDefaultValue("BOOLEAN", "yes") ?? "", /"true" or "false"/);

    assert.equal(validateParameterDefaultValue("VEC<STRING>", '["GET","POST"]'), null);
    assert.match(validateParameterDefaultValue("VEC<STRING>", "[1,2]") ?? "", /array of strings/);

    assert.equal(
      validateParameterDefaultValue("MAP<STRING,STRING>", '{"Accept":"application/json"}'),
      null,
    );
    assert.match(
      validateParameterDefaultValue("MAP<STRING,STRING>", '["not-a-map"]') ?? "",
      /JSON object/,
    );
  });

  it("ensures all built-in presets pass validation with zero errors or warnings", () => {
    for (const preset of ConnectorTemplateModel.PRESETS) {
      const issues = ConnectorTemplateModel.issues(preset.name, "1.0.0", preset.body);
      assert.deepEqual(
        issues,
        [],
        `Preset ${preset.id} produced unexpected issues: ${JSON.stringify(issues)}`,
      );
    }
  });

  it("detects undeclared, unused and mistyped placeholders and applies one-click fixes", () => {
    const pullPreset = ConnectorTemplateModel.PRESETS.find((p) => p.id === "http-pull")!;
    let body = ConnectorTemplateModel.withInteraction(pullPreset.body, {
      dataAccess: {
        protocol: "HTTP",
        urlTemplate: "{{__UPSTREAM_URL__}}",
        method: "{{__HTTP_METHODS__}}",
      },
    });

    let issues = ConnectorTemplateModel.issues("tpl", "1.0", body);
    const undeclaredUrl = issues.find((i) => i.id === "undeclared-UPSTREAM_URL");
    const undeclaredMethods = issues.find((i) => i.id === "undeclared-HTTP_METHODS");
    const unusedBase = issues.find((i) => i.id === "unused-BASE_URL");
    assert.ok(undeclaredUrl?.fix);
    assert.ok(undeclaredMethods?.fix);
    assert.ok(unusedBase?.fix);

    body = undeclaredUrl!.fix!.apply(body);
    body = undeclaredMethods!.fix!.apply(body);
    body = unusedBase!.fix!.apply(body);
    assert.deepEqual(ConnectorTemplateModel.issues("tpl", "1.0", body), []);

    // Force a type mismatch on HTTP_METHODS (STRING where VEC<STRING> is required) and apply fix.
    body = {
      ...body,
      parameters: body.parameters.map((p) =>
        p.name === "HTTP_METHODS" ? { ...p, paramType: "STRING" } : p,
      ),
    };
    issues = ConnectorTemplateModel.issues("tpl", "1.0", body);
    const typeIssue = issues.find((i) => i.id === "type-HTTP_METHODS");
    assert.ok(typeIssue?.fix);
    body = typeIssue!.fix!.apply(body);
    assert.deepEqual(ConnectorTemplateModel.issues("tpl", "1.0", body), []);

    // Rename UPSTREAM_URL -> TARGET_ENDPOINT and verify URL template is rewritten too.
    const idx = body.parameters.findIndex((p) => p.name === "UPSTREAM_URL");
    const renamed = ConnectorTemplateModel.renameParameter(body, idx, "TARGET_ENDPOINT");
    assert.equal(
      ConnectorTemplateModel.interaction(renamed).dataAccess?.urlTemplate,
      "{{__TARGET_ENDPOINT__}}",
    );
    assert.deepEqual(ConnectorTemplateModel.issues("tpl", "1.0", renamed), []);
  });

  it("enforces Kafka SASL auth matrix and client property allowlist", () => {
    const kafkaPreset = ConnectorTemplateModel.PRESETS.find((p) => p.id === "kafka-push")!;
    const badKafka = ConnectorTemplateModel.withInteraction(
      { ...kafkaPreset.body, authentication: ConnectorTemplateModel.authOfType("API_KEY") },
      {
        subscribe: {
          ...ConnectorTemplateModel.interaction(kafkaPreset.body).subscribe,
          protocol: "KAFKA",
          brokers: "{{__KAFKA_BROKERS__}}",
          topic: "{{__KAFKA_TOPIC__}}",
          securityProtocol: "SASL_SSL",
          clientProperties: { "bootstrap.servers": "evil:9092" },
        },
      },
    );
    const ids = ConnectorTemplateModel.issues("kafka-bad", "1.0", badKafka).map((i) => i.id);
    assert.ok(ids.includes("sasl"));
    assert.ok(ids.includes("kafka-auth"));
    assert.ok(ids.includes("kafka-prop-bootstrap.servers"));
  });

  it("renders ConnectorTemplateBuilder markup for HTTP Pull, HTTP Push and Kafka SASL presets", () => {
    for (const preset of ConnectorTemplateModel.PRESETS) {
      const html = renderToStaticMarkup(
        <ConnectorTemplateBuilder value={preset.body} onChange={() => {}} />,
      );
      assert.ok(html.includes("How the data flows"));
      assert.ok(html.includes("Authentication"));
      assert.ok(html.includes("Parameters"));
    }
  });
});
