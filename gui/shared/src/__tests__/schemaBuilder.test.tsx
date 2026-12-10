import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { renderToStaticMarkup } from "react-dom/server";
import { JSON_SCHEMA_DIALECT, SchemaTrees } from "shared/src/data/schemas";
import { SchemaApi } from "shared/src/data/schemaApi";
import { SchemaBuilder } from "shared/src/components/schemas/SchemaBuilder";
import { Visibility, type SchemaVersionView } from "shared/src/data/orval/model";

describe("SchemaTrees, SchemaApi & SchemaBuilder", () => {
  it("round-trips nested JSON Schema objects, arrays, nullability and extra keywords", () => {
    const input = {
      $schema: JSON_SCHEMA_DIALECT,
      title: "TelemetryReading",
      description: "Hourly station telemetry",
      type: "object",
      additionalProperties: false,
      required: ["stationId", "readings"],
      properties: {
        stationId: {
          type: "string",
          format: "uuid",
          description: "Station identifier",
          pattern: "^[0-9a-f-]+$",
        },
        note: {
          type: ["string", "null"],
        },
        readings: {
          type: "array",
          minItems: 1,
          items: {
            type: "object",
            required: ["kwh"],
            properties: {
              kwh: { type: "number", minimum: 0 },
            },
          },
        },
      },
    };

    const tree = SchemaTrees.fromJsonSchema(input);
    assert.ok(tree);
    assert.equal(SchemaTrees.count(tree.fields), 4);
    assert.deepEqual(SchemaTrees.problems(tree.fields), {});

    const roundTripped = SchemaTrees.toJsonSchema(tree);
    assert.deepEqual(roundTripped, input);
  });

  it("returns null for non-object root schemas and flags empty or duplicate sibling field names", () => {
    assert.equal(SchemaTrees.fromJsonSchema({ type: "array", items: { type: "string" } }), null);
    assert.equal(SchemaTrees.fromJsonSchema("not-an-object"), null);

    const f1 = SchemaTrees.field("id", "string");
    const f2 = SchemaTrees.field("id", "integer");
    const f3 = SchemaTrees.field("   ", "boolean");
    const problems = SchemaTrees.problems([f1, f2, f3]);
    assert.equal(problems[f2.key], '"id" appears twice.');
    assert.equal(problems[f3.key], "Every field needs a name.");
  });

  it("parses single JSON, top-level record arrays, NDJSON and hosted schema URLs in SchemaApi", () => {
    assert.deepEqual(SchemaApi.samples("", true), []);
    assert.deepEqual(SchemaApi.samples('{"a":1}', true), [{ a: 1 }]);
    assert.deepEqual(SchemaApi.samples('[{"a":1},{"a":2}]', true), [{ a: 1 }, { a: 2 }]);
    assert.deepEqual(SchemaApi.samples('[{"a":1},{"a":2}]', false), [[{ a: 1 }, { a: 2 }]]);
    assert.deepEqual(SchemaApi.samples('{"a":1}\n{"a":2}\n', true), [{ a: 1 }, { a: 2 }]);
    assert.throws(() => SchemaApi.samples('{"a":1}\n{broken}', true), /Line 2 is not JSON/);

    assert.deepEqual(
      SchemaApi.hosted("https://provider.example/open/schemas/urn%3Aschema%3A1/v3"),
      { id: "urn:schema:1", version: 3 },
    );
    assert.equal(SchemaApi.hosted("https://external.example/schema.json"), null);
  });

  it("renders SchemaBuilder for both a new schema and a new version over a base schema", () => {
    const freshHtml = renderToStaticMarkup(
      <SchemaBuilder onSaved={() => {}} onCancel={() => {}} />,
    );
    assert.ok(freshHtml.includes("Save schema"));
    assert.ok(freshHtml.includes("Sample documents"));
    assert.ok(freshHtml.includes("Infer schema"));

    const base: SchemaVersionView = {
      id: "urn:schema:energy",
      version: 2,
      title: "Energy readings",
      description: "Meter samples",
      visibility: Visibility.Public,
      url: "http://127.0.0.1:1200/open/schemas/urn:schema:energy/v2",
      sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
      createdAt: "2026-12-10T00:00:00Z",
      usedBy: [],
      schema: {
        type: "object",
        required: ["kwh"],
        properties: { kwh: { type: "number" } },
      },
    };
    const nextVersionHtml = renderToStaticMarkup(
      <SchemaBuilder base={base} onSaved={() => {}} onCancel={() => {}} />,
    );
    assert.ok(nextVersionHtml.includes("Save version 3"));
    assert.ok(nextVersionHtml.includes("Fields (1)"));
  });
});
