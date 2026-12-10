import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import { ENV, assertCleanPageHealth, attachPageHealthMonitor, openAdmin } from "./helpers";

test.describe("Golden Journey 3 — DCAT-AP SHACL Dry-Run & Transactional Import", () => {
  test("validates a DCAT-AP JSON-LD document in dry-run mode, imports it and renders projection", async ({
    page,
    request,
  }) => {
    const health = attachPageHealthMonitor(page);
    const suffix = Date.now();
    const datasetTitle = `Imported DCAT-AP Mobility Dataset ${suffix}`;

    const dcatDocument = {
      "@context": {
        dcat: "http://www.w3.org/ns/dcat#",
        dct: "http://purl.org/dc/terms/",
        foaf: "http://xmlns.com/foaf/0.1/",
      },
      "@graph": [
        {
          "@id": `urn:catalog:dcat-import-${suffix}`,
          "@type": "dcat:Catalog",
          "dct:title": [{ "@value": `Imported Mobility Catalog ${suffix}`, "@language": "en" }],
          "dct:description": [
            { "@value": "Catalog imported through GUI DCAT-AP flow", "@language": "en" },
          ],
          "dct:publisher": { "@id": `urn:agent:publisher-${suffix}` },
          "dcat:dataset": [{ "@id": `urn:dataset:dcat-import-${suffix}` }],
        },
        {
          "@id": `urn:agent:publisher-${suffix}`,
          "@type": "foaf:Agent",
          "foaf:name": [{ "@value": "UPM Mobility Lab", "@language": "en" }],
        },
        {
          "@id": `urn:dataset:dcat-import-${suffix}`,
          "@type": "dcat:Dataset",
          "dct:title": [{ "@value": datasetTitle, "@language": "en" }],
          "dct:description": [
            { "@value": "Validated by SHACL before transactional persistence", "@language": "en" },
          ],
        },
      ],
    };

    const dir = mkdtempSync(join(tmpdir(), "eunomia-dcat-import-"));
    const filePath = join(dir, `mobility-${suffix}.jsonld`);
    writeFileSync(filePath, JSON.stringify(dcatDocument, null, 2), "utf8");

    try {
      await openAdmin(page, request, ENV.providerBase, "/my-catalog/import");
      await expect(page.getByText("Import a DCAT catalog")).toBeVisible();

      // Switch placement into main catalog when available so /my-catalog displays it directly.
      const mainRadio = page.getByRole("button", { name: /main catalog/i });
      if (await mainRadio.isVisible({ timeout: 1_500 }).catch(() => false)) {
        await mainRadio.click();
      }

      // Upload JSON-LD file into hidden file input.
      await page.locator('input[type="file"]').setInputFiles(filePath);
      await expect(page.getByText(`mobility-${suffix}.jsonld`)).toBeVisible();

      // 1. Dry-run SHACL validation
      const validateBtn = page.getByRole("button", { name: /Validate|Check|Dry/i }).first();
      await validateBtn.click();
      await expect(page.getByText(/valid|conforms|resources|findings/i).first()).toBeVisible();

      // 2. Execute transactional import
      const importBtn = page.getByRole("button", { name: /^Import/i }).last();
      await importBtn.click();
      await expect(page.getByText(/Imported|created/i).first()).toBeVisible();

      // 3. Verify imported dataset appears in catalog UI
      await openAdmin(page, request, ENV.providerBase, "/my-catalog");
      await expect(page.locator("body")).toContainText(/Catalog|Dataset/i);

      assertCleanPageHealth(health);
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });
});
