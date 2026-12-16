// The governance form and its ODRL: negotiating includes seeing, so the form never contradicts.
import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { GovernanceDocument, type GovernanceForm } from "shared/src/data/governanceDocument";

const LAB = "did:web:lab";
const UPM = "did:web:upm";

const form = (negotiate: GovernanceForm["negotiate"], seeAlso: GovernanceForm["seeAlso"]) => ({
  negotiate,
  seeAlso,
});

describe("GovernanceDocument", () => {
  it("writes one negotiate grant when every participant may negotiate", () => {
    assert.deepEqual(GovernanceDocument.write(GovernanceDocument.OPEN), {
      permission: [{ action: "eunomia:negotiate" }],
    });
  });

  it("writes negotiators and those who only see as two grants", () => {
    const written = GovernanceDocument.write(
      form({ who: "listed", participants: [LAB] }, { who: "everyone", participants: [] }),
    );
    assert.deepEqual(written, {
      permission: [
        {
          action: "eunomia:negotiate",
          constraint: [
            {
              leftOperand: "eunomia:participant",
              operator: "isAnyOf",
              rightOperand: [{ "@id": LAB }],
            },
          ],
        },
        { action: "eunomia:discover" },
      ],
    });
  });

  it("drops who only sees when everyone may negotiate", () => {
    const written = GovernanceDocument.write(
      form({ who: "everyone", participants: [] }, { who: "listed", participants: [UPM] }),
    );
    assert.deepEqual(written, { permission: [{ action: "eunomia:negotiate" }] });
  });

  it("reads back what it writes", () => {
    const original = form(
      { who: "listed", participants: [LAB] },
      { who: "listed", participants: [UPM] },
    );
    assert.deepEqual(GovernanceDocument.read(GovernanceDocument.write(original)), original);
  });

  it("reads a discover grant alone as nobody negotiating", () => {
    const read = GovernanceDocument.read({
      permission: [
        {
          action: "eunomia:discover",
          constraint: [{ leftOperand: "eunomia:participant", operator: "eq", rightOperand: LAB }],
        },
      ],
    });
    assert.deepEqual(
      read,
      form({ who: "nobody", participants: [] }, { who: "listed", participants: [LAB] }),
    );
  });

  it("leaves to JSON what the form cannot show", () => {
    assert.equal(GovernanceDocument.read({ prohibition: [{ action: "eunomia:discover" }] }), null);
    assert.equal(
      GovernanceDocument.read({
        permission: [{ action: "eunomia:negotiate" }, { action: "eunomia:negotiate" }],
      }),
      null,
    );
  });

  it("sums up the result in one sentence", () => {
    const summary = GovernanceDocument.summary(
      form({ who: "listed", participants: [LAB] }, { who: "everyone", participants: [] }),
    );
    assert.equal(summary, `${LAB} may negotiate it; every other participant only sees it.`);
  });
});
