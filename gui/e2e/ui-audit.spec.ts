// Screenshots every admin page, list and detail, in dark and light, for a visual review.
// Opt-in: UI_AUDIT=1 npx playwright test e2e/ui-audit.spec.ts (writes test-results/ui-audit/).
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { test, type Page } from "@playwright/test";
import { ENV, openAdmin } from "./helpers";

/** A page to capture; `detail` also opens the first link under it whose path matches. */
interface Shot {
  name: string;
  path: string;
  detail?: RegExp;
}

const SHOTS: Shot[] = [
  { name: "01-home", path: "/" },
  { name: "02-catalog", path: "/catalog" },
  { name: "03-participants", path: "/participants", detail: /\/participants\/[^/]+$/ },
  { name: "04-connections-sent", path: "/connections/sent" },
  { name: "05-connections-received", path: "/connections/received" },
  { name: "06-vc-requests", path: "/authority" },
  {
    name: "07-negotiations",
    path: "/contract-negotiation",
    detail: /\/contract-negotiation\/[^/]+$/,
  },
  { name: "08-agreements", path: "/agreements", detail: /\/agreements\/[^/]+$/ },
  { name: "09-transfers", path: "/transfer-process", detail: /\/transfer-process\/[^/]+$/ },
  { name: "10-my-catalog", path: "/my-catalog", detail: /\/catalog\/[^/]+\/dataset\/[^/]+$/ },
  { name: "11-my-catalog-new", path: "/my-catalog/new" },
  { name: "12-my-catalog-import", path: "/my-catalog/import" },
  {
    name: "13-schemas",
    path: "/my-catalog/schemas",
    detail: /\/my-catalog\/schemas\/(?!new)[^/]+$/,
  },
  {
    name: "14-policies",
    path: "/my-catalog/policies",
    detail: /\/my-catalog\/policies\/(?!new)[^/]+$/,
  },
  { name: "15-policies-new", path: "/my-catalog/policies/new" },
  {
    name: "16-connectors",
    path: "/my-catalog/connectors",
    detail: /\/my-catalog\/connectors\/(?!new)[^/]+$/,
  },
  { name: "17-connectors-new", path: "/my-catalog/connectors/new" },
  { name: "18-wallet-info", path: "/wallet/info" },
  { name: "19-wallet-did", path: "/wallet/did" },
  { name: "20-wallet-credentials", path: "/wallet/credentials" },
  { name: "21-wallet-keys", path: "/wallet/keys" },
  { name: "22-keystore-parameters", path: "/keystore/parameters" },
  { name: "23-keystore-secrets", path: "/keystore/secrets" },
  { name: "24-keystore-config", path: "/keystore/config" },
  { name: "25-events-feed", path: "/events/feed" },
  { name: "26-events-subscriptions", path: "/events/subscriptions" },
  { name: "27-events-dlq", path: "/events/dlq" },
  { name: "28-present", path: "/wallet/oidc4vp" },
  { name: "29-receive", path: "/wallet/oidc4vci" },
  { name: "30-extensions", path: "/extensions" },
];

const THEMES = (process.env.UI_AUDIT_THEMES ?? "dark,light").split(",");
const OUT = join("test-results", "ui-audit");

test.describe("UI audit screenshots", () => {
  test.skip(!process.env.UI_AUDIT, "Set UI_AUDIT=1 to capture the audit screenshots");
  test.use({ viewport: { width: 1440, height: 900 } });
  test.setTimeout(15 * 60_000);

  for (const theme of THEMES) {
    test(`captures every page in ${theme}`, async ({ page, request }) => {
      const dir = join(OUT, theme);
      mkdirSync(dir, { recursive: true });
      await page.addInitScript((t) => localStorage.setItem("eunomia.theme", t), theme);

      for (const shot of SHOTS) {
        await openAdmin(page, request, ENV.providerBase, shot.path);
        await settle(page);
        await page.screenshot({ path: join(dir, `${shot.name}.png`), fullPage: true });
        if (!shot.detail) continue;

        if (!(await openFirstDetail(page, shot.detail))) continue;
        await settle(page);
        await page.screenshot({ path: join(dir, `${shot.name}-detail.png`), fullPage: true });
      }
    });
  }
});

/** Waits for the data and the loading indicators to go quiet. */
async function settle(page: Page): Promise<void> {
  await page.waitForLoadState("networkidle", { timeout: 10_000 }).catch(() => undefined);
  await page.waitForTimeout(600);
}

/** Opens the first detail under a list: a matching link, else a click on the first table row. */
async function openFirstDetail(page: Page, pattern: RegExp): Promise<boolean> {
  const href = await firstMatchingLink(page, pattern);
  if (href) {
    await page.goto(href);
    return true;
  }
  const row = page.locator("table tbody tr").first();
  if (!(await row.isVisible().catch(() => false))) return false;
  const before = page.url();
  await row.click();
  await page
    .waitForURL((url) => url.toString() !== before, { timeout: 5_000 })
    .catch(() => undefined);
  return page.url() !== before && pattern.test(new URL(page.url()).pathname);
}

/** The first link on the page whose path matches, as an absolute URL. */
async function firstMatchingLink(page: Page, pattern: RegExp): Promise<string | undefined> {
  const hrefs = await page
    .locator("a[href]")
    .evaluateAll((as) => as.map((a) => (a as HTMLAnchorElement).href));
  return hrefs.find((h) => pattern.test(new URL(h).pathname));
}
