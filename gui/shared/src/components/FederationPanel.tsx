import { useEffect, useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Network } from "lucide-react";
import { toast } from "sonner";
import { Badge, Button, Card, ConfirmDialog, FormatDate } from "@eunomia/ui";
import { ConnectPeerForm } from "shared/src/components/ConnectPeerForm";
import { FormatDid } from "shared/src/components/ui/format-did";
import { customInstance } from "shared/src/data/orval-mutator";
import type { CrawlStatus } from "shared/src/data/orval/model/crawlStatus";
import { usePeerConnections } from "shared/src/data/peerConnection";
import { getGetFederatedParticipantsQueryKey } from "shared/src/data/orval/federation/federation";
import type { FederatedParticipant } from "shared/src/data/useFederatedCatalog";
import type { FederationState } from "shared/src/data/useFederation";
import { accessFor, standingOf, type EnrollmentState } from "shared/src/lib/federation";

const ENROLLMENT: Record<EnrollmentState, { label: string; state: string }> = {
  enrolled: { label: "Enrolled", state: "success" },
  elsewhere: { label: "Enrolled by another user", state: "success" },
  "in-progress": { label: "Request in progress", state: "process" },
  none: { label: "Not enrolled", state: "default" },
};

const CRAWL: Record<CrawlStatus["state"], { label: string; state: string }> = {
  ok: { label: "Crawled", state: "success" },
  failed: { label: "Crawl failed", state: "danger" },
  pending: { label: "Not crawled yet", state: "process" },
  no_access: { label: "Crawl not granted", state: "warn" },
};

const PURPOSE = {
  enroll: "to enroll this connector in its catalog",
  read: "for read access to its catalog",
};

interface FederationPanelProps {
  federation: Extract<FederationState, { state: "ready" }>;
  myParticipantId: string | undefined;
}

/** This connector in the federated catalog: enrollment (G1), its crawl (G2) and read access (G3).
 *  Enrollment and crawl are separate: an enrolled agent may not have granted the crawl yet. */
export const FederationPanel = ({ federation, myParticipantId }: FederationPanelProps) => {
  const { info, listing } = federation;
  const queryClient = useQueryClient();
  const connections = usePeerConnections();
  const [asking, setAsking] = useState<"enroll" | "read" | "resume" | null>(null);
  const [unenrolling, setUnenrolling] = useState(false);

  const listed =
    listing.state === "ok"
      ? listing.catalog.participants.find((p) => p.participant_id === myParticipantId)
      : undefined;
  const grants = connections.grantsOf(info.did);
  const standing = standingOf(grants, !!listed);

  // A grant approved or ended changes what the catalog lets this connector read.
  const grantsKey = grants.map((g) => `${g.id}:${g.status}`).join();
  const seenGrants = useRef(grantsKey);
  useEffect(() => {
    if (seenGrants.current === grantsKey) return;
    seenGrants.current = grantsKey;
    void queryClient.invalidateQueries({ queryKey: getGetFederatedParticipantsQueryKey() });
  }, [grantsKey, queryClient]);

  // The form closes once what it asked for stands.
  const done =
    (asking === "enroll" &&
      (standing.enrollment === "enrolled" || standing.enrollment === "elsewhere")) ||
    (asking === "read" && listing.state === "ok") ||
    (asking === "resume" && !standing.pending);
  useEffect(() => {
    if (done) setAsking(null);
  }, [done]);

  const enrollment = ENROLLMENT[standing.enrollment];
  const peer: FederatedParticipant = {
    participant_id: info.did,
    participant_nick: info.name,
    participant_type: "Federated catalog",
    base_url: info.url,
  };

  const refresh = () =>
    queryClient.invalidateQueries({
      predicate: (q) =>
        typeof q.queryKey[0] === "string" &&
        (q.queryKey[0].startsWith("/peer-connection") || q.queryKey[0].startsWith("/federation")),
    });

  // Every grant holding the enrollment ends; the catalog withdraws the agent with the last one.
  const unenroll = async () => {
    for (const grant of standing.enrolling) {
      await customInstance(`/peer-connection/request/${encodeURIComponent(grant.id)}`, {
        method: "DELETE",
      });
    }
    toast.success(`Unenrolled from ${info.name}.`);
    await refresh();
  };

  const busy = !!standing.pending || connections.isLoading;

  return (
    <Card className="space-y-4 p-4">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex min-w-0 items-start gap-3">
          <Network className="mt-0.5 h-5 w-5 shrink-0 text-muted-foreground" />
          <div className="min-w-0">
            <h2 className="text-sm font-semibold text-text">{info.name}</h2>
            <p className="text-xs text-muted-foreground">
              Federated catalog · <FormatDid did={info.did} />
            </p>
            <p className="break-all font-mono text-xs text-muted-foreground">{info.url}</p>
          </div>
        </div>
        <div className="flex flex-wrap gap-2">
          {standing.pending && !asking && (
            <Button size="sm" variant="outline" onClick={() => setAsking("resume")}>
              Continue request
            </Button>
          )}
          {standing.enrollment === "none" && !busy && !asking && (
            <Button size="sm" onClick={() => setAsking("enroll")}>
              Enroll
            </Button>
          )}
          {listing.state === "denied" && !busy && !asking && (
            <Button size="sm" variant="outline" onClick={() => setAsking("read")}>
              Request read access
            </Button>
          )}
          {standing.enrollment === "enrolled" && !asking && (
            <Button size="sm" variant="outline" onClick={() => setUnenrolling(true)}>
              Unenroll
            </Button>
          )}
        </div>
      </div>

      <dl className="grid grid-cols-1 gap-3 text-xs sm:grid-cols-3">
        <div className="space-y-1">
          <dt className="text-muted-foreground">Enrollment</dt>
          <dd className="flex flex-wrap items-center gap-2">
            <Badge variant="status" state={enrollment.state}>
              {enrollment.label}
            </Badge>
            {listed?.enrolled_at && (
              <span className="text-muted-foreground">
                since <FormatDate date={listed.enrolled_at} />
              </span>
            )}
          </dd>
        </div>
        <div className="space-y-1">
          <dt className="text-muted-foreground">Crawl of my catalog</dt>
          <dd className="space-y-1">
            {listed ? (
              <>
                <span className="flex flex-wrap items-center gap-2">
                  <Badge variant="status" state={CRAWL[listed.crawl.state].state}>
                    {CRAWL[listed.crawl.state].label}
                  </Badge>
                  {listed.crawl.crawled_at && (
                    <span className="text-muted-foreground">
                      last <FormatDate date={listed.crawl.crawled_at} />
                    </span>
                  )}
                </span>
                {listed.crawl.error && (
                  <p className="break-words text-destructive">{listed.crawl.error}</p>
                )}
                {listed.crawl.state === "no_access" && (
                  <p className="text-muted-foreground">
                    Approve the catalog's request in{" "}
                    <Link to="/connections/received" className="underline">
                      received connections
                    </Link>
                    .
                  </p>
                )}
              </>
            ) : (
              <span className="text-muted-foreground">
                {listing.state === "ok"
                  ? "Not listed"
                  : "Shown with read access to the federated catalog"}
              </span>
            )}
          </dd>
        </div>
        <div className="space-y-1">
          <dt className="text-muted-foreground">Read access</dt>
          <dd>
            {listing.state === "ok" ? (
              <Badge variant="status" state="success">
                Granted
              </Badge>
            ) : listing.state === "denied" ? (
              <Badge variant="status" state="default">
                Not granted
              </Badge>
            ) : listing.state === "error" ? (
              <span className="flex items-center gap-2">
                <span className="text-destructive">
                  Could not read the catalog{listing.status ? ` (HTTP ${listing.status})` : ""}
                </span>
                <Button size="sm" variant="link" onClick={listing.retry}>
                  Retry
                </Button>
              </span>
            ) : (
              <span className="text-muted-foreground">Checking…</span>
            )}
          </dd>
        </div>
      </dl>

      {asking && (
        <div className="rounded-lg border border-line p-4">
          <ConnectPeerForm
            key={asking}
            participant={peer}
            known={{ id: info.did, accessUrl: info.access_url }}
            access={asking === "resume" ? undefined : accessFor(info, asking, standing)}
            purpose={asking === "resume" ? undefined : PURPOSE[asking]}
            pending={asking === "resume" ? standing.pending?.id : undefined}
            onSent={() => void refresh()}
          />
          <div className="mt-2 flex justify-end">
            <Button size="sm" variant="ghost" onClick={() => setAsking(null)}>
              Close
            </Button>
          </div>
        </div>
      )}

      <ConfirmDialog
        open={unenrolling}
        onOpenChange={setUnenrolling}
        title={`Unenroll from ${info.name}?`}
        description="The catalog stops crawling this connector and drops it from its listing."
        confirmLabel="Unenroll"
        destructive
        onConfirm={unenroll}
      >
        Read access asked for together with the enrollment ends too; ask for it again to keep
        reading the federated catalog.
      </ConfirmDialog>
    </Card>
  );
};

export default FederationPanel;
