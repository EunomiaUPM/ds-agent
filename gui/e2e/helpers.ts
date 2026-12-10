import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, type APIRequestContext, type Page } from "@playwright/test";

export const ENV = {
  providerBase: (process.env.PROVIDER_BASE_URL ?? "http://127.0.0.1:1200").replace(/\/$/, ""),
  consumerBase: (process.env.CONSUMER_BASE_URL ?? "http://127.0.0.1:1100").replace(/\/$/, ""),
  providerInternal: (process.env.PROVIDER_INTERNAL_URL ?? "http://provider:1200").replace(/\/$/, ""),
  consumerInternal: (process.env.CONSUMER_INTERNAL_URL ?? "http://consumer:1100").replace(/\/$/, ""),
  authorityUrl: (process.env.AUTHORITY_URL ?? "http://127.0.0.1:1500").replace(/\/$/, ""),
  authorityInternal: (
    process.env.AUTHORITY_INTERNAL_URL ?? "http://heimdall-authority:1500"
  ).replace(/\/$/, ""),
  keycloakUrl: (process.env.KEYCLOAK_URL ?? "http://127.0.0.1:18090").replace(/\/$/, ""),
  keycloakRealm: process.env.KEYCLOAK_REALM ?? "eunomia",
  keycloakClientId: process.env.KEYCLOAK_CLIENT_ID ?? "eunomia-cli",
  keycloakClientSecret: process.env.KEYCLOAK_CLIENT_SECRET ?? "eunomia-qa-cli-secret",
  oidcUser: process.env.EUNOMIA_OIDC_USER ?? "root-admin",
  oidcPassword: process.env.EUNOMIA_OIDC_PASSWORD ?? "root-admin-password",
  mockHostUrl: (process.env.MOCK_HOST_URL ?? "http://127.0.0.1:18080").replace(/\/$/, ""),
  mockInternalUrl: (process.env.MOCK_INTERNAL_URL ?? "http://mock-services:8080").replace(
    /\/$/,
    "",
  ),
};

export interface PageHealthMonitor {
  jsErrors: string[];
  server5xx: string[];
  allow5xxPatterns: RegExp[];
}

/** Records uncaught JS runtime errors and unexpected HTTP 5xx responses on a page. */
export function attachPageHealthMonitor(
  page: Page,
  allow5xxPatterns: RegExp[] = [],
): PageHealthMonitor {
  const monitor: PageHealthMonitor = {
    jsErrors: [],
    server5xx: [],
    allow5xxPatterns,
  };

  page.on("pageerror", (err) => {
    monitor.jsErrors.push(`pageerror: ${err.message}`);
  });

  page.on("console", (msg) => {
    if (msg.type() !== "error") return;
    const text = msg.text();
    if (
      text.includes("Failed to load resource: the server responded with a status of 4") ||
      text.includes("WebSocket connection")
    ) {
      return;
    }
    monitor.jsErrors.push(`console.error: ${text}`);
  });

  page.on("response", (res) => {
    const status = res.status();
    if (status >= 500) {
      const url = res.url();
      if (monitor.allow5xxPatterns.some((re) => re.test(url))) return;
      monitor.server5xx.push(`${status} ${res.request().method()} ${url}`);
    }
  });

  return monitor;
}

/** Asserts zero uncaught JS errors and zero unexpected HTTP 5xx responses occurred. */
export function assertCleanPageHealth(monitor: PageHealthMonitor): void {
  expect(monitor.jsErrors, `Unexpected JS runtime errors:\n${monitor.jsErrors.join("\n")}`).toEqual(
    [],
  );
  expect(
    monitor.server5xx,
    `Unexpected HTTP 5xx responses:\n${monitor.server5xx.join("\n")}`,
  ).toEqual([]);
}

let cachedBearerToken: string | null | undefined;

/** Obtains an OIDC Bearer token from Keycloak when running against an OIDC-protected stack. */
export async function resolveAuthHeaders(
  request: APIRequestContext,
): Promise<Record<string, string>> {
  if (cachedBearerToken === undefined) {
    try {
      const probe = await request.get(`${ENV.providerBase}/admin/api/me`);
      if (probe.status() === 200) {
        cachedBearerToken = null;
      } else {
        const tokenRes = await request.post(
          `${ENV.keycloakUrl}/realms/${ENV.keycloakRealm}/protocol/openid-connect/token`,
          {
            form: {
              grant_type: "password",
              client_id: ENV.keycloakClientId,
              client_secret: ENV.keycloakClientSecret,
              username: ENV.oidcUser,
              password: ENV.oidcPassword,
            },
          },
        );
        if (tokenRes.ok()) {
          const json = (await tokenRes.json()) as { access_token?: string };
          cachedBearerToken = json.access_token ?? null;
        } else {
          cachedBearerToken = null;
        }
      }
    } catch {
      cachedBearerToken = null;
    }
  }
  return cachedBearerToken ? { Authorization: `Bearer ${cachedBearerToken}` } : {};
}

/** Navigates to an `/admin/...` route, completing OIDC sign-in or header forwarding automatically. */
export async function openAdmin(
  page: Page,
  request: APIRequestContext,
  baseUrl: string,
  adminSubPath = "/",
): Promise<void> {
  const headers = await resolveAuthHeaders(request);
  if (headers.Authorization) {
    await page.setExtraHTTPHeaders(headers);
  }
  const normalized = adminSubPath.startsWith("/") ? adminSubPath : `/${adminSubPath}`;
  await page.goto(`${baseUrl}/admin${normalized}`);

  const signInHeading = page.getByText("Eunomia DS-Agent Admin");
  if (await signInHeading.isVisible({ timeout: 1_500 }).catch(() => false)) {
    const signInBtn = page.getByRole("button", { name: /sign in/i });
    if (await signInBtn.isVisible().catch(() => false)) {
      await signInBtn.click();
      await page.locator("#username").fill(ENV.oidcUser);
      await page.locator("#password").fill(ENV.oidcPassword);
      await page.locator("#kc-login").click();
      await page.waitForURL(new RegExp(`${baseUrl}/admin`));
    }
  }
}

/** Generates a fresh ECDSA P-256 X.509 certificate + PKCS#8 private key PEM bundle via OpenSSL. */
export function generateTestPemBundle(commonName: string): {
  certificate: string;
  privateKey: string;
  combined: string;
} {
  const dir = mkdtempSync(join(tmpdir(), "eunomia-e2e-cert-"));
  try {
    const keyPath = join(dir, "key.pem");
    const certPath = join(dir, "cert.pem");
    execFileSync(
      "openssl",
      [
        "req",
        "-x509",
        "-newkey",
        "ec",
        "-pkeyopt",
        "ec_paramgen_curve:prime256v1",
        "-nodes",
        "-keyout",
        keyPath,
        "-out",
        certPath,
        "-days",
        "30",
        "-subj",
        `/C=ES/O=Eunomia QA/CN=${commonName}`,
      ],
      { stdio: "pipe" },
    );
    const certificate = readFileSync(certPath, "utf8").trim();
    const privateKey = readFileSync(keyPath, "utf8").trim();
    return { certificate, privateKey, combined: `${certificate}\n${privateKey}\n` };
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}
