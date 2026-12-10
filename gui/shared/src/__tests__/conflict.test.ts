import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { isConflict } from "shared/src/lib/conflict";
import { HttpError } from "shared/src/data/orval-mutator";

describe("conflict detection (conflict.ts)", () => {
  it("recognizes HttpError 409 Conflict and 412 Precondition Failed", () => {
    assert.equal(isConflict(new HttpError(409, { error: "CONFLICT" })), true);
    assert.equal(isConflict(new HttpError(412, { error: "PRECONDITION_FAILED" })), true);
  });

  it("recognizes plain response objects carrying status 409 or 412", () => {
    assert.equal(isConflict({ status: 409, message: "conflict" }), true);
    assert.equal(isConflict({ status: 412 }), true);
  });

  it("recognizes Error and string messages matching conflict phrases", () => {
    assert.equal(isConflict(new Error("Optimistic version conflict on catalog row")), true);
    assert.equal(isConflict(new Error("It changed meanwhile, reload first")), true);
    assert.equal(isConflict("409 VERSION CONFLICT"), true);
  });

  it("returns false for non-conflict HTTP errors and unrelated failures", () => {
    assert.equal(isConflict(new HttpError(400, { message: "Bad request" })), false);
    assert.equal(isConflict(new HttpError(404, { message: "Not found" })), false);
    assert.equal(isConflict(new HttpError(502, { message: "Upstream error" })), false);
    assert.equal(isConflict({ status: 200 }), false);
    assert.equal(isConflict(new Error("Network timeout")), false);
    assert.equal(isConflict(null), false);
    assert.equal(isConflict(undefined), false);
  });
});
