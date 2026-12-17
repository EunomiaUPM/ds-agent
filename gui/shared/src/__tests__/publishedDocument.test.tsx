import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { renderToStaticMarkup } from "react-dom/server";
import {
  agreementUrl,
  PublicAgreementLink,
  PublishedCatalogLink,
  ResourceLink,
} from "../components/catalog/PublishedDocument";

const active = { id: "urn:agreement:abc", state: "ACTIVE", published: true };

describe("Published documents", () => {
  it("uses the gateway origin and keeps agreement identifiers in one segment", () => {
    assert.equal(
      agreementUrl(active, "https://provider.test/admin/api"),
      "https://provider.test/open/urn:agreement:abc",
    );
    assert.equal(
      agreementUrl({ ...active, id: "urn:agreement:a/b?#" }, "/admin/api"),
      "/open/urn:agreement:a%2Fb%3F%23",
    );
  });
  it("does not offer an anonymous URL for unpublished or inactive agreements", () => {
    for (const agreement of [
      { ...active, published: false },
      { ...active, state: "EXPIRED" },
    ]) {
      assert.equal(renderToStaticMarkup(<PublicAgreementLink agreement={agreement} />), "");
    }
    assert.match(
      renderToStaticMarkup(<PublicAgreementLink agreement={active} compact />),
      /Open public agreement/,
    );
  });
  it("uses legacy visibility only when the provider omits the publication flag", () => {
    const legacy = { id: active.id, state: active.state, visibility: "Public" } as const;
    assert.equal(agreementUrl(legacy, ""), "/open/urn:agreement:abc");
    assert.equal(agreementUrl({ ...legacy, published: false }), null);
    assert.equal(agreementUrl({ ...legacy, visibility: "Private" }), null);
    assert.equal(agreementUrl({ ...legacy, visibility: "Anonymous" }), null);
    assert.equal(agreementUrl({ ...legacy, state: "EXPIRED" }), null);
  });
  it("links to the full catalog using the selected authenticated profile", () => {
    for (const profile of ["dsp", "dcat3", "dcat-ap"] as const) {
      const html = renderToStaticMarkup(
        <PublishedCatalogLink id="urn:catalog:one" profile={profile} />,
      );
      assert.ok(
        html.includes("/admin/api/catalogs/urn:catalog:one/profiles/" + profile + "?format=jsonld"),
      );
      assert.doesNotMatch(html, /\/open\/|\/public\/|limit=/);
    }
  });
  it("accepts only web URLs for external resource links", () => {
    assert.equal(
      renderToStaticMarkup(<ResourceLink href="javascript:void(0)" label="Schema" />),
      "",
    );
    assert.match(
      renderToStaticMarkup(<ResourceLink href="https://example.org/schema" label="Schema" />),
      /noopener noreferrer/,
    );
  });
});
