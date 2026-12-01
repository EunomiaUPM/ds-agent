import { customInstance } from "shared/src/data/orval-mutator";
import type { AgentResponse } from "shared/src/data/agentOutcome";

/** Who asks for the presentation, as the agent checked it against the peer. */
export type VerifierCheck =
  | { state: "verified"; did: string }
  /** Signed, with no peer to check it against (a Gaia-X Dispatcher). */
  | { state: "signed"; did: string }
  | { state: "mismatch"; did: string }
  | { state: "same_origin" }
  | { state: "unsigned" }
  | { state: "untrusted"; reason: string };

export interface ResolvedPresentation {
  uri: string;
  request: {
    requested?: {
      dcql?: { credentials?: CredentialQuery[]; credential_sets?: CredentialSet[] };
      definition?: { input_descriptors?: { id: string }[] };
    };
  } | null;
  verifier: VerifierCheck;
  /** What the wallet holds for the request and presents by default, when it can tell. */
  preview?: Preview | null;
}

export interface Preview {
  /** Per credential query, the held credentials that answer it, newest first. */
  available: Record<string, { id: string; types: string[] }[]>;
  /** Per credential query, the credentials the wallet presents unless told otherwise. */
  default?: Record<string, string[]> | null;
}

export interface CredentialQuery {
  id: string;
  meta?: { type_values?: string[][] };
}

export interface CredentialSet {
  options: string[][];
  required?: boolean;
}

/** Per credential query, the ids of the held credentials to present. */
export type Choice = Record<string, string[]>;

/** What came of presenting to a Gaia-X Dispatcher: the credential, or where it sends the holder. */
export interface DispatcherOutcome {
  received: boolean;
  redirect_uri?: string;
}

const resolved = (res: { status: number; data: ResolvedPresentation }) =>
  res.status === 200 ? res.data : null;

/** The pending request under `path` (`…/oid4vp/{id}`), unanswered; `null` if it cannot be read. */
export const resolvePending = (path: string): Promise<ResolvedPresentation | null> =>
  customInstance<{ status: number; data: ResolvedPresentation }>(`${path}/resolve`, {
    method: "POST",
  })
    .then(resolved)
    .catch(() => null);

/** Presents to the pending request under `path` with `choice` (the wallet's own without it), or
 *  refuses it. */
export const answerPending = (path: string, action: "present" | "refuse", choice?: Choice) =>
  customInstance<AgentResponse>(`${path}/${action}`, {
    method: "POST",
    data: action === "present" && choice ? { choice } : undefined,
  });

/** A Gaia-X Dispatcher's request `uri`, unanswered; `null` if it cannot be read. */
export const resolveDispatcher = (uri: string): Promise<ResolvedPresentation | null> =>
  customInstance<{ status: number; data: ResolvedPresentation }>("/gaia/dispatcher/resolve", {
    method: "POST",
    data: { uri },
  })
    .then(resolved)
    .catch(() => null);

/** Presents to a Gaia-X Dispatcher's request `uri` with `choice`, and claims what it offers. */
export const presentToDispatcher = (uri: string, choice?: Choice) =>
  customInstance<{ status: number; data: DispatcherOutcome }>("/gaia/dispatcher", {
    method: "POST",
    data: { uri, choice },
  }).then((res) => res.data);
