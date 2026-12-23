import { Loader2 } from "lucide-react";
import { useEffect, useState } from "react";
import {
  Button,
  FormatDate,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@eunomia/ui";
import { FormatDid } from "shared/src/components/ui/format-did";
import { Visibility } from "shared/src/data/orval/model/visibility";
import { connectToPeer } from "shared/src/data/orval/onboard/onboard";
import { customInstanceRaw as customInstance } from "shared/src/data/orval-mutator";
import { outcomeFailure, reportOutcome, type AgentResponse } from "shared/src/data/agentOutcome";
import { discoverPeer } from "shared/src/data/peerConnection";
import { PresentationReview } from "shared/src/components/PresentationReview";
import { fade, Reveal } from "shared/src/components/ui/reveal";
import { presentBody, type ResolvedPresentation } from "shared/src/data/presentation";
import { usePresentationChoice } from "shared/src/hooks/usePresentationChoice";
import { blocks } from "shared/src/lib/presentation";

import { useQueryClient } from "@tanstack/react-query";

import type { FederatedParticipant } from "shared/src/data/useFederatedCatalog";
import type { AccessItem } from "shared/src/data/orval/model/accessItem";

/** What each visibility means for a connection. */
export const VISIBILITY_HELP: Record<Visibility, string> = {
  Private: "Only you and the roles above you.",
  Anonymous: "Everyone, without your name.",
  Public: "Everyone.",
};

/** An approved grant to widen to a dataset it does not cover yet, or to the catalog without one. */
export interface WidenAccess {
  grantId: string;
  datasetId?: string;
  title?: string;
}

/** A peer whose DID and grant endpoint are already known, so its DID document is not fetched. */
export interface KnownPeer {
  id: string;
  accessUrl: string;
}

interface ConnectPeerFormProps {
  participant: FederatedParticipant;
  /** Skips discovering the peer from its base URL. */
  known?: KnownPeer;
  /** What to ask for; the peer's catalog when absent. */
  access?: AccessItem[];
  /** What the request is for, in place of "access to its catalog". */
  purpose?: string;
  /** Widens this grant instead of asking for a new one. */
  widen?: WidenAccess;
  /** Resumes this pending grant: shows what it asks for instead of asking again. */
  pending?: string;
  /** Called once the request is sent; the grant may still be on its way. */
  onSent?: () => void;
  onCancel?: () => void;
}

/** Asks `participant` for a grant, then shows who asks for which credentials before presenting. */
export const ConnectPeerForm = ({
  participant,
  known,
  access,
  purpose,
  widen,
  pending,
  onSent,
  onCancel,
}: ConnectPeerFormProps) => {
  const queryClient = useQueryClient();
  const [visibility, setVisibility] = useState<Visibility>("Private");
  const [sending, setSending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [grantId, setGrantId] = useState<string | null>(null);
  const [resolved, setResolved] = useState<ResolvedPresentation | null>(null);
  const [awaiting, setAwaiting] = useState(false);
  const nick = participant.participant_nick || "this participant";

  const refresh = () =>
    queryClient.invalidateQueries({
      predicate: (q) =>
        typeof q.queryKey[0] === "string" && q.queryKey[0].startsWith("/peer-connection"),
    });

  const run = async (step: () => Promise<void>) => {
    setSending(true);
    setError(null);
    try {
      await step();
    } catch (err: any) {
      setError(err?.message || "Something went wrong.");
    } finally {
      setSending(false);
    }
  };

  const resolve = async (id: string) => {
    setGrantId(id);
    const presentation = await customInstance<{ status: number; data: ResolvedPresentation }>(
      `/peer-connection/oid4vp/${encodeURIComponent(id)}/resolve`,
      { method: "POST" },
    );
    if (presentation.status === 200) {
      setResolved(presentation.data);
    } else {
      setAwaiting(true);
      onSent?.();
    }
  };

  useEffect(() => {
    if (pending) run(() => resolve(pending));
  }, [pending]);

  const widenAccess = (target: WidenAccess) =>
    run(async () => {
      const answer = await customInstance<{ status: number; data: { pending?: boolean } }>(
        `/peer-connection/request/${encodeURIComponent(target.grantId)}/access`,
        { method: "POST", data: target.datasetId ? { dataset: target.datasetId } : {} },
      );
      await refresh();
      if (answer.status === 200 && answer.data.pending) {
        await resolve(target.grantId);
      } else {
        onSent?.();
      }
    });

  const connect = () =>
    run(async () => {
      const peer = known ?? (await discoverPeer(participant.base_url));
      const answer = await connectToPeer({
        id: peer.id,
        nick,
        url: peer.accessUrl,
        ...(access ? { access } : {}),
        visibility,
        auto: false,
        requested: true,
      });
      const id = (answer.data as { id?: string } | undefined)?.id;
      await refresh();
      if (!id) {
        onSent?.();
        return;
      }
      await resolve(id);
    });

  const review = usePresentationChoice(resolved);
  const { choice, presentable } = review;

  const answer = (action: "present" | "refuse") =>
    run(async () => {
      const res = await customInstance<AgentResponse>(
        `/peer-connection/oid4vp/${encodeURIComponent(grantId!)}/${action}`,
        { method: "POST", data: action === "present" ? presentBody(choice) : undefined },
      );
      // Toasted before the refresh: a failed presentation ends the grant, and the page then
      // swaps this form for a new one, losing the inline error.
      reportOutcome(res);
      await refresh();
      const failure = outcomeFailure(res);
      if (failure) {
        throw new Error(failure);
      }
      if (action === "present") {
        setResolved(null);
        setAwaiting(true);
        onSent?.();
      } else {
        onCancel?.();
      }
    });

  const visibilityRow = !!resolved && !widen && !pending;

  return (
    <div className="text-sm">
      {/* Both lines share one cell, so one fades into the other. */}
      <div className="grid">
        <p aria-hidden={!!resolved} className={`[grid-area:1/1] ${fade(!resolved)}`}>
          {widen?.datasetId ? (
            <>
              <strong>{nick}</strong> needs more access for{" "}
              <strong>{widen.title || widen.datasetId}</strong>. Do you want to continue?
            </>
          ) : (
            <>
              You're asking <strong>{nick}</strong> {purpose ?? "for access to its catalog"}.
            </>
          )}
        </p>
        <p
          aria-hidden={!resolved}
          className={`[grid-area:1/1] ${fade(!!resolved)}`}
        >
          <strong>{nick}</strong> asks for these credentials before granting access.
        </p>
      </div>
      {/* Rows spaced by their own padding, not a gap: a folded row then takes no room. */}
      <dl className="mt-4 grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 rounded-lg border border-line bg-surface-2 px-3 py-[9px] text-xs [&>dd]:py-[3px] [&>dt]:py-[3px]">
        <dt className="text-muted-foreground">DID</dt>
        <dd>
          <FormatDid did={participant.participant_id} />
        </dd>
        <dt className="text-muted-foreground">URL</dt>
        <dd className="font-mono break-all">{participant.base_url}</dd>
        <dt className="text-muted-foreground">Type</dt>
        <dd>{participant.participant_type}</dd>
        {participant.saved_at && (
          <>
            <dt className="text-muted-foreground">Member since</dt>
            <dd>
              <FormatDate date={participant.saved_at} />
            </dd>
          </>
        )}
        {participant.is_vc_issued != null && (
          <>
            <dt className="text-muted-foreground">Credential</dt>
            <dd>{participant.is_vc_issued ? "Issued by the authority" : "Not issued yet"}</dd>
          </>
        )}
        {/* Once sent, the visibility chosen can no longer change: it becomes one more row. */}
        <div
          aria-hidden={!visibilityRow}
          className={`col-span-2 grid grid-cols-subgrid transition-[grid-template-rows,opacity] duration-150 ease-out motion-reduce:transition-none ${
            visibilityRow ? "grid-rows-[1fr] opacity-100" : "grid-rows-[0fr] opacity-0"
          }`}
        >
          <div className="col-span-2 grid min-h-0 grid-cols-subgrid overflow-hidden">
            <dt className="py-[3px] text-muted-foreground">Visibility</dt>
            <dd className="py-[3px]">{visibility}</dd>
          </div>
        </div>
      </dl>
      <Reveal show={!widen && !pending && !resolved} className="space-y-1.5 pt-4">
        <span className="text-xs font-semibold uppercase tracking-wider text-muted-foreground">
          Visibility
        </span>
        <Select
          value={visibility}
          onValueChange={(v) => setVisibility(v as Visibility)}
          disabled={sending || !!grantId}
        >
          <SelectTrigger>
            <SelectValue />
          </SelectTrigger>
          <SelectContent className="z-[110]">
            {Object.values(Visibility).map((v) => (
              <SelectItem key={v} value={v}>
                {v}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <p className="text-xs text-muted-foreground">
          Who else sees this connection: {VISIBILITY_HELP[visibility].toLowerCase()}
        </p>
      </Reveal>

      <Reveal show={!!resolved} className="pt-4">
        {resolved && <PresentationReview resolved={resolved} nick={nick} review={review} />}
      </Reveal>

      {error && <p className="mt-4 text-xs text-destructive">{error}</p>}
      <div className="mt-4 flex justify-end gap-2">
        {resolved ? (
          <>
            <Button size="sm" variant="ghost" onClick={() => answer("refuse")} disabled={sending}>
              Refuse
            </Button>
            <Button
              size="sm"
              onClick={() => answer("present")}
              disabled={sending || blocks(resolved.verifier) || !presentable}
            >
              {sending ? <Loader2 className="mr-2 h-4 w-4 animate-spin" /> : null}
              Present credentials
            </Button>
          </>
        ) : awaiting ? (
          <p className="flex items-center gap-2 text-xs text-muted-foreground">
            <Loader2 className="h-4 w-4 animate-spin" />
            Waiting for {nick} to accept your request.
          </p>
        ) : pending ? (
          sending && <Loader2 className="h-4 w-4 animate-spin" />
        ) : (
          <>
            {onCancel && (
              <Button size="sm" variant="ghost" onClick={onCancel} disabled={sending}>
                Cancel
              </Button>
            )}
            <Button
              size="sm"
              onClick={() => (widen ? widenAccess(widen) : connect())}
              disabled={sending}
            >
              {sending ? (
                <>
                  <Loader2 className="mr-2 h-4 w-4 animate-spin" />
                  Requesting…
                </>
              ) : widen ? (
                "Continue"
              ) : (
                "Request access"
              )}
            </Button>
          </>
        )}
      </div>
    </div>
  );
};

export default ConnectPeerForm;
