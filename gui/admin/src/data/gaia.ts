import { customInstance } from "@eunomia/ui";

/** A Gaia-X compliance service that a known authority advertises in its DID document. */
export type GaiaService = { name: string; endpoint: string };

/** `host.docker.internal` does not resolve in the browser; it fetches through 127.0.0.1. */
const browserHost = (url: string): string =>
  url.replace(/(^https?:\/\/)host\.docker\.internal/, "$1127.0.0.1");

/** The `GaiaXCompliance` services in the DID documents of the known authorities. */
export async function discoverGaiaServices(): Promise<GaiaService[]> {
  const res = await customInstance<{
    status: number;
    data: { items?: { participant_id: string; participant_nick?: string; base_url?: string }[] };
  }>("/mates/all?type=Authority&limit=100", { method: "GET" });
  const authorities = (res.data?.items ?? []).filter((a) => a.base_url);
  const found = await Promise.all(
    authorities.map(async (a) => {
      try {
        const base = browserHost((a.base_url ?? "").replace(/\/$/, ""));
        const doc = await fetch(`${base}/.well-known/did.json`).then((r) => r.json());
        return ((doc.service ?? []) as { type: string; serviceEndpoint: string }[])
          .filter((s) => s.type === "GaiaXCompliance")
          .map((s) => ({ name: a.participant_nick || a.participant_id, endpoint: s.serviceEndpoint }));
      } catch {
        return [];
      }
    }),
  );
  return found.flat();
}
