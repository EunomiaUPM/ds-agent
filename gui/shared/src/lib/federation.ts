// The federated catalog as this user stands with it: enrolled or not (G1), allowed to read it (G3),
// and its listing as catalog-browser participants. Pure, so the screens and tests share it.

import type { AccessItem } from "shared/src/data/orval/model/accessItem";
import type { FederatedCatalog } from "shared/src/data/orval/model/federatedCatalog";
import type { Federation } from "shared/src/data/orval/model/federation";
import type { SentGrant } from "shared/src/data/orval/model/sentGrant";
import type { ListedParticipant } from "shared/src/data/useParticipantList";

export const ENROLLMENT_TYPE = "https://w3id.org/gnap4ds/enrollment";

const OPEN_STATUSES = ["Pending", "Processing"];

/** Whether `granted` holds the enrollment in the federated catalog. */
export const grantsEnrollment = (granted: AccessItem[]) =>
  granted.some((access) => access.type === ENROLLMENT_TYPE);

/** Whether `granted` lets this user read the federated catalog. */
export const grantsRead = (granted: AccessItem[]) =>
  granted.some((access) => access.type.endsWith("/catalog"));

/**
 * `enrolled`: a grant of this user holds the enrollment. `elsewhere`: the catalog lists this
 * connector, through a grant of another user. `in-progress`: a request of this user is on its way.
 */
export type EnrollmentState = "enrolled" | "elsewhere" | "in-progress" | "none";

export interface FederationStanding {
  enrollment: EnrollmentState;
  /** A grant of this user covers reading the catalog. */
  read: boolean;
  /** This user's approved grants that hold the enrollment; unenrolling ends them all. */
  enrolling: SentGrant[];
  /** This user's latest request still on its way, resumed instead of asking again. */
  pending?: SentGrant;
}

/** Where this user stands, from their own grants with the catalog (newest first) and whether the
 *  catalog lists this connector. */
export const standingOf = (grants: SentGrant[], listed: boolean): FederationStanding => {
  const approved = grants.filter((g) => g.status === "Approved");
  const enrolling = approved.filter((g) => grantsEnrollment(g.granted ?? []));
  const pending = grants.find((g) => OPEN_STATUSES.includes(g.status));
  const enrollment: EnrollmentState =
    enrolling.length > 0 ? "enrolled" : pending ? "in-progress" : listed ? "elsewhere" : "none";
  return {
    enrollment,
    read: approved.some((g) => grantsRead(g.granted ?? [])),
    enrolling,
    pending,
  };
};

/**
 * What to ask the catalog for. Every request makes a new grant, and auth presents the latest one
 * it holds, so it also asks again for what this user already has.
 */
export const accessFor = (
  federation: Federation,
  want: "enroll" | "read",
  standing: FederationStanding,
): AccessItem[] => [
  ...(want === "enroll" || standing.enrollment === "enrolled" ? federation.enrollment_access : []),
  ...(want === "read" || standing.read ? federation.read_access : []),
];

const originOf = (url: string | null | undefined) => {
  try {
    return url ? new URL(url).origin : "";
  } catch {
    return "";
  }
};

/** Where a dataset of a participant is shown from. */
export type DatasetSource =
  /** The participant offers it now: it can be negotiated. */
  | "live"
  /** Only in the federated copy: the participant answered without it. */
  | "withdrawn"
  /** The federated copy; the participant was not asked, or did not answer. */
  | "copy"
  | "none";

/** `answered`: whether the participant was read; `live`: what it said of the dataset. */
export const datasetSource = (read: {
  live?: unknown;
  answered: boolean;
  copy?: unknown;
}): DatasetSource => {
  if (read.live) return "live";
  if (!read.copy) return "none";
  return read.answered ? "withdrawn" : "copy";
};

/** The participants of the listing, as the catalog browser shows them. */
export const listedParticipants = (listing: FederatedCatalog): ListedParticipant[] =>
  listing.participants.map((p) => ({
    participant_id: p.participant_id,
    participant_nick: p.name || p.participant_id,
    participant_type: "Agent",
    base_url: originOf(p.dsp_url),
    enrolled_at: p.enrolled_at ?? undefined,
    crawl: p.crawl,
    federated_catalog: (p.catalog as Record<string, unknown> | undefined) ?? undefined,
  }));
