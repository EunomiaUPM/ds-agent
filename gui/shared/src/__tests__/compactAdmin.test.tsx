import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { renderToStaticMarkup } from "react-dom/server";
import { QueryTable } from "shared/src/components/QueryTable";
import { shortReference } from "shared/src/lib/shortReference";
import { catalogPage } from "shared/src/lib/catalogPage";

function table(pending: boolean, failed: boolean, data?: { id: string }[]) {
  return renderToStaticMarkup(
    <QueryTable<{ id: string }>
      pending={pending}
      loading={pending}
      failed={failed}
      retry={() => {}}
      data={data}
      columns={[{ header: "Record", accessorKey: "id" }]}
      keyExtractor={(row) => row.id}
      emptyMessage="No transfers yet"
      hideToolbar
    />,
  );
}

describe("Compact admin", () => {
  it("renders a loading skeleton before the first result", () => {
    const initial = table(true, false);
    assert.match(initial, /Loading records/);
    assert.doesNotMatch(initial, /No transfers yet/);
  });
  it("offers a retry instead of a false empty state", () => {
    const failed = table(false, true);
    assert.match(failed, /Retry/);
    assert.doesNotMatch(failed, /No transfers yet/);
  });
  it("shows a verified empty response", () =>
    assert.match(table(false, false, []), /No transfers yet/));
  it("preserves previous rows during a refresh and after a refresh error", () => {
    assert.match(table(true, false, [{ id: "saved" }]), /saved/);
    const failed = table(false, true, [{ id: "saved" }]);
    assert.match(failed, /saved/);
    assert.match(failed, /Showing previous results/);
  });
  it("disambiguates references with matching prefixes", () => {
    const items = [
      { id: "urn:agreement:12345678-abcdef" },
      { id: "urn:agreement:12345678-a01234" },
    ];
    assert.equal(shortReference(items[0].id), "12345678");
    assert.notEqual(shortReference(items[0].id, items), shortReference(items[1].id, items));
    assert.equal(shortReference("urn:a:xyz", [{ id: "urn:b:xyz" }]), "urn:a:xyz");
  });
  it("restores only the requested slice and clamps after filtering", () => {
    const rows = Array.from({ length: 657 }, (_, i) => i);
    assert.deepEqual(catalogPage(rows, 2, 20).rows, rows.slice(20, 40));
    assert.equal(catalogPage(rows, 99).rows.length, 7);
    assert.equal(catalogPage([], 4).page, 1);
    assert.equal(catalogPage(rows, 2, 12).rows[0], 12);
  });
});

import { CatalogViews } from "shared/src/data/catalog";
import { groupActivity } from "shared/src/lib/groupActivity";
import type { EventEnvelope } from "shared/src/data/orval/model/eventEnvelope";

describe("Catalog and grouped activity", () => {
  it("extracts distribution counts and names from management graphs", () => {
    const items = CatalogViews.list(
      {
        "@graph": [
          { "@id": "d1", title: "Weather" },
          { "@id": "d2", title: "Traffic" },
        ],
      },
      CatalogViews.distribution,
    );
    assert.deepEqual(
      items.map((item) => item.title),
      ["Weather", "Traffic"],
    );
    assert.equal(CatalogViews.list({ "@graph": [] }, CatalogViews.distribution).length, 0);
  });
  it("keeps events with different record types separate even for identical IDs", () => {
    const events = [
      { id: "first", topic: "transfers:started", payload: { transfer_id: "t1" } },
      { id: "second", topic: "agreements:created", payload: { agreement_id: "t1" } },
      { id: "third", topic: "transfers:completed", payload: { transfer_id: "t1" } },
      { id: "fourth", topic: "agent:ready", payload: {} },
    ] as EventEnvelope[];
    assert.deepEqual(
      groupActivity(events).map((g) => g.entries.map((e) => e.id)),
      [["first", "third"], ["second"], ["fourth"]],
    );
  });
});

import { recordParams, transferElapsed } from "../lib/recordFilters";

describe("Record filters", () => {
  it("maps participant links to the API field supported by each list", () => {
    for (const [kind, key] of [
      ["agreements", "providerId"],
      ["contract-negotiation", "associatedAgentPeer"],
      ["sent", "participant_id"],
      ["received", "participant_nick"],
      ["transfer-process", "peer_participant_id"],
    ] as const) {
      assert.deepEqual(recordParams(kind, { peer: "sample", limit: 10 }), {
        [key]: "sample",
        limit: 10,
      });
    }
    assert.deepEqual(recordParams("agreements", { peer: "test", side: "consumer" }), {
      consumerId: "test",
    });
  });
  it("converts inclusive local dates without assuming a 24-hour day", () => {
    const bounds = recordParams("transfer-process", { fromDay: "2026-03-29", toDay: "2026-03-29" });
    assert.equal(Date.parse(String(bounds.created_after)), new Date(2026, 2, 29).getTime());
    assert.equal(Date.parse(String(bounds.created_before)), new Date(2026, 2, 30).getTime() - 1);
    assert.deepEqual(recordParams("sent", { fromDay: "2026-02-31" }), {});
  });
  it("shows elapsed time only for a valid pair of transitions", () => {
    const start = {
      stateTransitionFrom: "REQUESTED",
      stateTransitionTo: "STARTED",
      occurredAt: "2026-03-29T01:00:00Z",
    };
    const end = {
      stateTransitionFrom: "STARTED",
      stateTransitionTo: "COMPLETED",
      occurredAt: "2026-03-29T01:01:03Z",
    };
    assert.equal(transferElapsed([start, end]), "1 min 3 s");
    assert.equal(transferElapsed([start]), undefined);
    assert.equal(transferElapsed([end]), undefined);
  });
});
