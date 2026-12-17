import { expect, test } from "@playwright/test";
import { openAdmin } from "./helpers";

// Opt in on a seeded QA provider. Keep authentication on the provider and load
// the tested build from the local Vite origin, never an arbitrary external host.
test.describe("Compact administration", () => {
  test.skip(
    !process.env.COMPACT_AUDIT,
    "Requires a QA provider with participants, datasets and ten negotiations",
  );
  test("dialogs and selectors keep the agreements table in place", async ({ page, request }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    await openAdmin(page, request, "http://localhost:5184", "/agreements");
    const table = page.locator(".admin-workspace table").first();
    await expect(table.locator("tbody tr").first()).toBeVisible();
    await page.evaluate(() => document.fonts.ready.then(() => undefined));
    const edges = () => table.evaluate((element) => {
      const { left, right } = element.getBoundingClientRect();
      return [left, right];
    });
    const initial = await edges();
    for (const [trigger, overlay] of [
      [page.getByRole("combobox", { name: /State/i }), page.getByRole("listbox")],
      [page.getByRole("button", { name: "Quick navigation" }), page.getByRole("dialog")],
    ]) {
      await trigger.press("Enter");
      await expect(overlay).toBeVisible();
      await expect(page.locator("body[data-scroll-locked]")).toHaveCount(1);
      expect(await edges()).toEqual(initial);
      await page.keyboard.press("Escape");
      await expect(overlay).toBeHidden();
      await expect(page.locator("body[data-scroll-locked]")).toHaveCount(0);
      expect(await edges()).toEqual(initial);
    }
  });

  for (const theme of ["dark", "light"]) {
    for (const [width, height] of [
      [1280, 720],
      [1440, 900],
    ]) {
      test(`${theme} ${width} × ${height}`, async ({ page, request }, testInfo) => {
        const local = "http://localhost:5184";
        await page.setViewportSize({ width, height });
        await page.addInitScript((t) => localStorage.setItem("eunomia.theme", t), theme);
        for (const path of ["participants", "contract-negotiation", "my-catalog"]) {
          await openAdmin(page, request, local, "/" + path);
          const main = page.locator(".admin-workspace");
          await expect(main).toBeVisible();
          if (path === "my-catalog") {
            const dataset = main.locator('a[href*="/dataset/"]').first();
            await expect(dataset).toBeVisible();
            await expect(main.locator('[aria-busy="true"]')).toHaveCount(0);
            await page.screenshot({ path: testInfo.outputPath(path + ".png") });
            await main.getByRole("button", { name: "Table", exact: true }).click();
            await expect(main.locator("tbody tr").first()).toBeVisible();
            await expect(main.getByTitle("Next page")).toBeInViewport({ ratio: 1 });
            await dataset.click();
            await expect(main.getByRole("tab", { name: /Access policies/ })).toBeVisible();
            await page.goBack();
            await expect(main.getByRole("button", { name: "Table", exact: true })).toHaveAttribute(
              "aria-pressed",
              "true",
            );
            continue;
          }
          const rows = main
            .locator(".record-list tbody tr")
            .filter({ has: page.locator("td:not([colspan])") });
          await expect(rows.first()).toBeVisible();
          await expect(page.getByRole("progressbar", { name: "Loading page" })).toHaveCount(0);
          const edge = await main.locator("header:has(h1)").boundingBox();
          const table = await main.locator(".record-list table").first().boundingBox();
          expect(Math.abs(edge!.x - table!.x)).toBeLessThanOrEqual(1);
          expect(Math.abs(edge!.width - table!.width)).toBeLessThanOrEqual(2);
          if (path === "participants") {
            const offsets = await main.evaluate((el) => {
              const cells = Array.from(el.querySelectorAll(".agent-summary dl > div"));
              return Array.from(el.querySelectorAll("thead th")).map((th, i) =>
                Math.abs(th.getBoundingClientRect().left - cells[i].getBoundingClientRect().left),
              );
            });
            expect(offsets).toHaveLength(4);
            expect(Math.max(...offsets)).toBeLessThanOrEqual(2);
          }
          await page.evaluate(() => document.fonts.ready.then(() => true));
          await expect(main.locator("h1")).toHaveCSS("font-size", "18px");
          await expect(main.locator(".record-list th").first()).toHaveCSS("font-size", "11px");
          await expect(rows.first().locator("td").first()).toHaveCSS("font-size", "12px");
          const bounds = await rows.evaluateAll((rr) =>
            rr.map((row) => {
              const { top, bottom, height } = row.getBoundingClientRect();
              return { top, bottom, height };
            }),
          );
          await testInfo.attach(path + "-geometry", {
            body: JSON.stringify(bounds),
            contentType: "application/json",
          });
          await page.screenshot({ path: testInfo.outputPath(path + ".png") });
          expect.soft(bounds[0].top).toBeLessThanOrEqual(path === "participants" ? 300 : 200);
          if (path === "contract-negotiation") {
            expect
              .soft(bounds.filter((b) => b.top >= 0 && b.bottom <= height).length)
              .toBeGreaterThanOrEqual(10);
            await expect.soft(main.getByTitle("Next page")).toBeInViewport({ ratio: 1 });
            await expect.soft(main.getByText("No further actions")).toHaveCount(0);
          }
        }
        await page.getByRole("button", { name: "Quick navigation" }).click();
        const search = page.getByRole("combobox", { name: "Go to page" });
        await search.fill("oid4vp");
        await expect(
          page.getByRole("option", { name: "Present credentials (OID4VP)" }),
        ).toBeVisible();
        await search.press("Enter");
        await expect(page).toHaveURL(/wallet\/oidc4vp/);
        await expect(
          page.getByText("Receive credential (OID4VCI)", { exact: true }).first(),
        ).toBeVisible();
      });
    }
  }
});
