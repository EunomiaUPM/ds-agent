import { decodeJwtPayload } from "@/lib/jwt";

/** A requested entry of a received verification: a type, types any one of which does, or
 *  `one_of` options. */
export type Requested = string | string[] | { one_of: (string | string[])[] };

/** The options of a requested entry, each the types it needs together. */
export const requestedOptions = (wanted: Requested): string[][] =>
  typeof wanted === "string"
    ? [[wanted]]
    : Array.isArray(wanted)
      ? wanted.map((t) => [t])
      : wanted.one_of.map((option) => [option].flat());

/** The types of presented credentials (JWTs): in `vc` for VCDM 1.1, at the top for 2.0. */
export const presentedTypes = (vcs: string[] = []): string[] =>
  vcs.flatMap((jwt) => {
    const payload = decodeJwtPayload(jwt) as { vc?: { type?: unknown }; type?: unknown } | null;
    const types = payload?.vc?.type ?? payload?.type;
    return [types].flat().filter((t): t is string => typeof t === "string");
  });
