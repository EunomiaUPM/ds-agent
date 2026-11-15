import {
  AlertTriangle,
  Check,
  CheckCircle2,
  ChevronDown,
  Circle,
  CircleHelp,
  Copy,
  IdCard,
  Loader2,
  ShieldAlert,
  ShieldCheck,
  ShieldQuestion,
  ShieldX,
  X,
  type LucideIcon,
} from "lucide-react";
import { Fragment, type ReactNode, useEffect, useMemo, useState } from "react";
import QRCode from "react-qr-code";
import {
  Button,
  FormatDate,
  getFriendlyVCType,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from "@eunomia/ui";
import { FormatDid } from "shared/src/components/ui/format-did";
import { Visibility } from "shared/src/data/orval/model/visibility";
import { connectToPeer } from "shared/src/data/orval/onboard/onboard";
import { customInstance } from "shared/src/data/orval-mutator";
import { outcomeFailure, reportOutcome, type AgentResponse } from "shared/src/data/agentOutcome";
import { discoverPeer } from "shared/src/data/peerConnection";

import { useQueryClient } from "@tanstack/react-query";

import type { FederatedParticipant } from "shared/src/data/useFederatedCatalog";

/** What each visibility means for a connection. */
export const VISIBILITY_HELP: Record<Visibility, string> = {
  Private: "Only you and the roles above you.",
  Anonymous: "Everyone, without your name.",
  Public: "Everyone.",
};

/** Who asks for the presentation, as the agent checked it against the peer. */
type VerifierCheck =
  | { state: "verified"; did: string }
  | { state: "mismatch"; did: string }
  | { state: "same_origin" }
  | { state: "unsigned" }
  | { state: "untrusted"; reason: string };

interface ResolvedPresentation {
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

interface Preview {
  /** Per credential query, the held credentials that answer it, newest first. */
  available: Record<string, { id: string; types: string[] }[]>;
  /** Per credential query, the credentials the wallet presents unless told otherwise. */
  default?: Record<string, string[]> | null;
}

interface CredentialQuery {
  id: string;
  meta?: { type_values?: string[][] };
}

interface CredentialSet {
  options: string[][];
  required?: boolean;
}

/** One credential asked for: its options, any one of which does, each the types it needs. */
type Requirement = string[][];

/** The options of a credential query: each `type_values` set, by its most specific type. */
const queryOptions = (query: CredentialQuery): Requirement =>
  (query.meta?.type_values ?? [[]]).map((types) => [types[types.length - 1] ?? query.id]);

/** The credentials a request asks for. With `credential_sets`, one per required set. */
const requestedCredentials = (resolved: ResolvedPresentation): Requirement[] => {
  const requested = resolved.request?.requested;
  const queries = requested?.dcql?.credentials;
  if (!queries) return requested?.definition?.input_descriptors?.map((d) => [[d.id]]) ?? [];
  const sets = requested?.dcql?.credential_sets;
  if (!sets) return queries.map(queryOptions);
  const byId = new Map(queries.map((query) => [query.id, query]));
  return sets
    .filter((set) => set.required !== false)
    .map((set) =>
      set.options.flatMap((option) => {
        // An option of one query with alternatives is those alternatives.
        const parts = option.map((id) => {
          const query = byId.get(id);
          return query ? queryOptions(query) : [[id]];
        });
        return parts.length === 1 ? parts[0] : [parts.map((alternatives) => alternatives[0][0])];
      }),
    );
};

/** One way to answer an entry: the types it shows, the held credentials it takes (by query id),
 *  and the types not in the wallet. */
interface Way {
  types: string[];
  picks: Record<string, string[]>;
  missing: string[];
}

/** What the request asks for, entry by entry: fixed, one of several, or optional. */
interface Entry {
  kind: "required" | "choose" | "optional";
  ways: Way[];
}

/** The ways to answer `query`: one per `type_values` set, with the newest held credential of it. */
const queryWays = (query: CredentialQuery, preview: Preview): Way[] =>
  (query.meta?.type_values ?? [[]]).map((types) => {
    const name = types[types.length - 1] ?? query.id;
    const held = (preview.available[query.id] ?? []).find((vc) =>
      types.every((t) => vc.types.includes(t)),
    );
    return held
      ? { types: [name], picks: { [query.id]: [held.id] }, missing: [] }
      : { types: [name], picks: {}, missing: [name] };
  });

/** Several queries at once, each its first held way. */
const together = (parts: Way[][]): Way => {
  const chosen = parts.map((ways) => ways.find((w) => w.missing.length === 0) ?? ways[0]);
  return {
    types: chosen.flatMap((w) => w.types),
    picks: Object.assign({}, ...chosen.map((w) => w.picks)),
    missing: chosen.flatMap((w) => w.missing),
  };
};

/** The entries of a DCQL request: one per query, or one per credential set. */
const requestEntries = (resolved: ResolvedPresentation): Entry[] | null => {
  const dcql = resolved.request?.requested?.dcql;
  const preview = resolved.preview;
  if (!dcql?.credentials || !preview) return null;
  const kind = (ways: Way[], required = true): Entry["kind"] =>
    !required ? "optional" : ways.length === 1 ? "required" : "choose";
  if (!dcql.credential_sets) {
    return dcql.credentials.map((query) => {
      const ways = queryWays(query, preview);
      return { kind: kind(ways), ways };
    });
  }
  const byId = new Map(dcql.credentials.map((query) => [query.id, query]));
  const waysOf = (id: string): Way[] => {
    const query = byId.get(id);
    return query ? queryWays(query, preview) : [{ types: [id], picks: {}, missing: [id] }];
  };
  return dcql.credential_sets.map((set) => {
    // A set of one query with alternatives offers those alternatives.
    const ways =
      set.options.length === 1 && set.options[0].length === 1
        ? waysOf(set.options[0][0])
        : set.options.map((option) => together(option.map(waysOf)));
    return { kind: kind(ways, set.required !== false), ways };
  });
};

/** Whether `way` is what the wallet presents by default. */
const isDefault = (way: Way, chosen?: Record<string, string[]> | null) =>
  !!chosen &&
  way.missing.length === 0 &&
  Object.entries(way.picks).every(([query, ids]) => (chosen[query] ?? []).join() === ids.join());

/** Per entry, the way the wallet would take (-1: none). */
const defaultWays = (entries: Entry[], chosen?: Record<string, string[]> | null) =>
  entries.map((entry) => {
    const found = entry.ways.findIndex((way) => isDefault(way, chosen));
    if (found >= 0 || entry.kind === "optional") return found;
    return entry.ways.findIndex((way) => way.missing.length === 0);
  });

/** The types of a way, each marked held or missing. */
const WayTypes = ({ way }: { way: Way }) => (
  <span className="flex flex-wrap items-center gap-1">
    {way.types.map((type, k) => {
      const missing = way.missing.includes(type);
      return (
        <Fragment key={type}>
          {k > 0 && <span className="text-muted-foreground">+</span>}
          <span className={`inline-flex items-center gap-1 ${missing ? "text-muted-foreground" : ""}`}>
            {missing ? (
              <X className="h-3.5 w-3.5 shrink-0 text-destructive" />
            ) : (
              <Check className="h-3.5 w-3.5 shrink-0 text-emerald-500" />
            )}
            {getFriendlyVCType(type)}
          </span>
        </Fragment>
      );
    })}
  </span>
);

/** What a way lacks, if anything. */
const lacks = (way: Way) =>
  way.missing.length === 0
    ? null
    : way.missing.length === way.types.length
      ? "not in your wallet"
      : `missing ${way.missing.map(getFriendlyVCType).join(", ")}`;

/** One option to pick, as a card: its credentials one per line. */
const WayCard = ({
  title,
  way,
  selected,
  onPick,
}: {
  title: string;
  way?: Way;
  selected: boolean;
  /** Without it the card cannot be picked: the wallet lacks some credential. */
  onPick?: () => void;
}) => (
  <button
    type="button"
    onClick={onPick}
    disabled={!onPick}
    className={`w-full space-y-0.5 rounded-md px-2 py-1.5 text-left ${
      selected
        ? "border-2 border-brand-sky"
        : `border border-ink/10 ${onPick ? "hover:bg-ink/5" : "cursor-default"}`
    }`}
  >
    <span className="flex items-center justify-between">
      <span className={selected ? "font-medium" : "text-muted-foreground"}>{title}</span>
      {!onPick ? (
        <span className="text-destructive">missing {way?.missing.length}</span>
      ) : selected ? (
        <CheckCircle2 className="h-4 w-4 text-brand-sky" />
      ) : (
        <Circle className="h-4 w-4 text-muted-foreground" />
      )}
    </span>
    {way?.types.map((type) => {
      const missing = way.missing.includes(type);
      return (
        <span
          key={type}
          className={`flex items-center gap-1.5 ${missing ? "text-muted-foreground" : ""}`}
        >
          {missing ? (
            <X className="h-3.5 w-3.5 shrink-0 text-destructive" />
          ) : (
            <Check className="h-3.5 w-3.5 shrink-0 text-emerald-500" />
          )}
          {getFriendlyVCType(type)}
        </span>
      );
    })}
  </button>
);

/** The options the wallet cannot answer, folded; unfolded at first when `open`. Numbered from
 *  `first`, after the ones it can. */
const Unusable = ({ ways, first, open: unfolded }: { ways: Way[]; first: number; open: boolean }) => {
  const [open, setOpen] = useState(unfolded);
  return (
    <div className="text-muted-foreground">
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        className="flex items-center gap-1 hover:text-foreground"
      >
        <ChevronDown className={`h-3.5 w-3.5 transition-transform ${open ? "" : "-rotate-90"}`} />
        {ways.length} {ways.length === 1 ? "option" : "options"} you can't use
      </button>
      {open && (
        <div className="space-y-1.5 pt-1.5">
          {ways.map((way, j) => (
            <WayCard key={j} title={`Option ${first + j}`} way={way} selected={false} />
          ))}
        </div>
      )}
    </div>
  );
};

/** One credential type to present. */
const CredentialChip = ({ type }: { type: string }) => (
  <span className="inline-flex items-center gap-1.5 rounded-md border border-brand-sky/40 bg-brand-sky/10 px-2 py-1 text-xs font-medium">
    <IdCard className="h-4 w-4 shrink-0 text-brand-sky" />
    {getFriendlyVCType(type)}
  </span>
);

const blocks = (verifier: VerifierCheck) =>
  verifier.state === "mismatch" || verifier.state === "untrusted";

/** How long what appears waits for what leaves (both take 350 ms). */
const ENTER_DELAY_MS = 150;

const enterDelay = (show: boolean) => ({ transitionDelay: show ? `${ENTER_DELAY_MS}ms` : "0ms" });

const fade = (show: boolean) =>
  `transition-opacity duration-[350ms] ease-out ${show ? "opacity-100" : "opacity-0"}`;

/** Unfolds `children` when `show` and folds them away otherwise, height and opacity alike. */
const Reveal = ({
  show,
  className = "",
  children,
}: {
  show: boolean;
  className?: string;
  children: ReactNode;
}) => (
  <div
    aria-hidden={!show}
    style={enterDelay(show)}
    className={`grid transition-[grid-template-rows,opacity] duration-[350ms] ease-out ${
      show ? "grid-rows-[1fr] opacity-100" : "grid-rows-[0fr] opacity-0"
    }`}
  >
    <div className="min-h-0 overflow-hidden">
      <div className={className}>{children}</div>
    </div>
  </div>
);

/** A `?` that explains `children` on hover. */
const Hint = ({ children }: { children: ReactNode }) => (
  <TooltipProvider delayDuration={150}>
    <Tooltip>
      <TooltipTrigger asChild>
        <CircleHelp className="h-3.5 w-3.5 shrink-0 cursor-help text-muted-foreground" />
      </TooltipTrigger>
      {/* Above the popovers (z-[100]) the form may be shown in. */}
      <TooltipContent className="z-[110] max-w-xs text-xs">{children}</TooltipContent>
    </Tooltip>
  </TooltipProvider>
);

/** `uri` on one line, with a button to copy it whole. */
const CopyUri = ({ uri }: { uri: string }) => {
  const [copied, setCopied] = useState(false);
  const copy = () => {
    navigator.clipboard.writeText(uri);
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
  };
  return (
    <div className="flex items-center gap-2 rounded-md border border-ink/10 bg-background-800/40 p-2">
      <span title={uri} className="flex-1 truncate font-mono text-xs">
        {uri}
      </span>
      <Button variant="ghost" size="icon" className="h-7 w-7" onClick={copy} title="Copy">
        {copied ? <Check className="h-3 w-3 text-success-600" /> : <Copy className="h-3 w-3" />}
      </Button>
    </div>
  );
};

/** How each check of who asks reads, and what it means. */
const VERIFIER_VIEW: Record<
  VerifierCheck["state"],
  { label: string; help: string; tone: string; Icon: LucideIcon }
> = {
  verified: {
    label: "Verified request",
    help: "The request is signed with the DID of the participant you are connecting to, so it comes from them.",
    tone: "text-success-700 dark:text-success-400",
    Icon: ShieldCheck,
  },
  same_origin: {
    label: "Unsigned, same host",
    help: "The request is not signed, but the answer goes to the same host you sent your request to.",
    tone: "text-amber-600",
    Icon: ShieldQuestion,
  },
  unsigned: {
    label: "Unsigned request",
    help: "The request is not signed: who asks for your credentials cannot be checked.",
    tone: "text-amber-600",
    Icon: AlertTriangle,
  },
  mismatch: {
    label: "Not the participant",
    help: "The request is signed by another DID, not by the participant you are connecting to. Presenting is blocked.",
    tone: "text-destructive",
    Icon: ShieldAlert,
  },
  untrusted: {
    label: "Invalid signature",
    help: "The signature of the request could not be checked. Presenting is blocked.",
    tone: "text-destructive",
    Icon: ShieldX,
  },
};

const VerifierStatus = ({ verifier, nick }: { verifier: VerifierCheck; nick: string }) => {
  const { label, help, tone, Icon } = VERIFIER_VIEW[verifier.state];
  return (
    <div className="space-y-1">
      <p className={`flex items-center gap-2 text-sm font-medium ${tone}`}>
        <Icon className="h-5 w-5 shrink-0" />
        {label}
        <Hint>{help}</Hint>
      </p>
      <p className="pl-7 text-xs text-muted-foreground">
        {verifier.state === "verified" && `Signed by ${nick}`}
        {verifier.state === "mismatch" && (
          <>
            Signed by <FormatDid did={verifier.did} />
          </>
        )}
        {verifier.state === "untrusted" && verifier.reason}
      </p>
    </div>
  );
};


/** An approved grant to widen to a dataset it does not cover yet, or to the catalog without one. */
export interface WidenAccess {
  grantId: string;
  datasetId?: string;
  title?: string;
}

interface ConnectPeerFormProps {
  participant: FederatedParticipant;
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
  const [qrOpen, setQrOpen] = useState(false);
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
      const peer = await discoverPeer(participant.base_url);
      const answer = await connectToPeer({
        id: peer.id,
        nick,
        url: peer.accessUrl,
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

  const answer = (action: "present" | "refuse") =>
    run(async () => {
      const res = await customInstance<AgentResponse>(
        `/peer-connection/oid4vp/${encodeURIComponent(grantId!)}/${action}`,
        { method: "POST", data: action === "present" && choice ? { choice } : undefined },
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

  const credentials = resolved ? requestedCredentials(resolved) : [];
  const entries = useMemo(() => (resolved ? requestEntries(resolved) : null), [resolved]);
  const [picked, setPicked] = useState<number[]>([]);
  const [reviewing, setReviewing] = useState(false);
  const presentable =
    !entries ||
    entries.every((entry, i) => entry.kind === "optional" || (picked[i] ?? -1) >= 0);
  // Reset only for a new request: resolving the same one again keeps what the holder picked.
  const requestUri = entries ? resolved?.uri : undefined;
  useEffect(() => {
    if (!entries) return;
    const ways = defaultWays(entries, resolved?.preview?.default);
    setPicked(ways);
    // Unfolded when something is missing: the holder sees what.
    setReviewing(entries.some((entry, i) => entry.kind !== "optional" && ways[i] < 0));
  }, [requestUri]);
  const pick = (entry: number, way: number) =>
    setPicked((ways) => ways.map((w, i) => (i === entry ? way : w)));
  const choice = entries
    ? Object.assign(
        {},
        ...entries.map((entry, i) => (picked[i] >= 0 ? entry.ways[picked[i]]?.picks ?? {} : {})),
      )
    : undefined;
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
              You're asking <strong>{nick}</strong> for access to its catalog.
            </>
          )}
        </p>
        <p
          aria-hidden={!resolved}
          style={enterDelay(!!resolved)}
          className={`[grid-area:1/1] ${fade(!!resolved)}`}
        >
          <strong>{nick}</strong> asks for these credentials before granting access.
        </p>
      </div>
      {/* Rows spaced by their own padding, not a gap: a folded row then takes no room. */}
      <dl className="mt-4 grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 rounded-lg border border-ink/10 bg-background-800/40 px-3 py-[9px] text-xs [&>dd]:py-[3px] [&>dt]:py-[3px]">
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
          style={enterDelay(visibilityRow)}
          className={`col-span-2 grid grid-cols-subgrid transition-[grid-template-rows,opacity] duration-[350ms] ease-out ${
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
        {resolved && (
          <section className="space-y-3 rounded-lg border border-ink/10 p-3">
            <VerifierStatus verifier={resolved.verifier} nick={nick} />
            <div className="space-y-1.5">
              <div className="flex items-center justify-between gap-2">
                <span className="flex items-center gap-1.5 text-xs text-muted-foreground">
                  Credentials to present
                  <Hint>
                    Credentials from your wallet that {nick} will see. Your other credentials are not
                    presented.
                  </Hint>
                </span>
                {entries && (
                  <button
                    type="button"
                    onClick={() => setReviewing((open) => !open)}
                    className="flex items-center gap-1 text-xs text-brand-sky hover:underline"
                  >
                    {reviewing ? "Hide" : "Review"}
                    <ChevronDown
                      className={`h-3.5 w-3.5 transition-transform ${reviewing ? "rotate-180" : ""}`}
                    />
                  </button>
                )}
              </div>
              {entries ? (
                <>
                  <Reveal show={!reviewing}>
                    <div className="flex flex-wrap gap-1.5">
                      {entries.flatMap((entry, i) =>
                        (picked[i] ?? -1) >= 0
                          ? entry.ways[picked[i]].types.map((type) => (
                              <CredentialChip key={`${i}-${type}`} type={type} />
                            ))
                          : [],
                      )}
                    </div>
                  </Reveal>
                  <Reveal show={reviewing}>
                    <div className="space-y-2 text-xs">
                      {entries.map((entry, i) =>
                        entry.kind === "required" ? (
                          <div
                            key={i}
                            className="flex items-center justify-between gap-2 rounded-md border border-ink/10 px-2 py-1.5"
                          >
                            <WayTypes way={entry.ways[0]} />
                            <span className="shrink-0 text-muted-foreground">
                              {lacks(entry.ways[0]) ?? "Required"}
                            </span>
                          </div>
                        ) : (
                          <div key={i} className="space-y-1.5 rounded-md border border-ink/10 p-2">
                            <span className="block text-muted-foreground">
                              {entry.kind === "optional" ? "Optional" : "Choose one"}
                            </span>
                            {entry.ways
                              .map((way, j) => ({ way, j }))
                              .filter(({ way }) => !lacks(way))
                              .map(({ way, j }, n) => (
                                <WayCard
                                  key={j}
                                  title={`Option ${n + 1}`}
                                  way={way}
                                  selected={picked[i] === j}
                                  onPick={() => pick(i, j)}
                                />
                              ))}
                            {entry.kind === "optional" && (
                              <WayCard
                                title="Don't present"
                                selected={picked[i] === -1}
                                onPick={() => pick(i, -1)}
                              />
                            )}
                            {entry.ways.some((way) => lacks(way)) && (
                              <Unusable
                                ways={entry.ways.filter((way) => lacks(way))}
                                first={entry.ways.filter((way) => !lacks(way)).length + 1}
                                open={entry.ways.every((way) => lacks(way))}
                              />
                            )}
                          </div>
                        ),
                      )}
                    </div>
                  </Reveal>
                </>
              ) : credentials.length > 0 ? (
                <div className="flex flex-wrap gap-2">
                  {credentials.map((options, idx) =>
                    options.length === 1 ? (
                      <Fragment key={idx}>
                        {options[0].map((type) => (
                          <CredentialChip key={type} type={type} />
                        ))}
                      </Fragment>
                    ) : (
                      <div
                        key={idx}
                        className="w-full space-y-1.5 rounded-md border border-dashed border-brand-sky/40 p-2"
                      >
                        <span className="block text-xs text-muted-foreground">One of</span>
                        <div className="flex flex-wrap gap-1.5">
                          {options.map((types, j) => (
                            <span
                              key={j}
                              className={
                                types.length > 1
                                  ? "flex w-full flex-wrap items-center gap-1 rounded-md border border-ink/10 p-1"
                                  : "inline-flex flex-wrap items-center gap-1"
                              }
                            >
                              {types.map((type, k) => (
                                <Fragment key={type}>
                                  {k > 0 && <span className="text-xs text-muted-foreground">+</span>}
                                  <CredentialChip type={type} />
                                </Fragment>
                              ))}
                            </span>
                          ))}
                        </div>
                      </div>
                    ),
                  )}
                </div>
              ) : (
                <p className="text-xs text-muted-foreground">The request could not be read.</p>
              )}
            </div>
          </section>
        )}
        {resolved && (
          <button
            type="button"
            onClick={() => setQrOpen((open) => !open)}
            className="mt-2 flex items-center gap-1 text-xs text-muted-foreground hover:text-foreground"
          >
            <ChevronDown className={`h-3.5 w-3.5 transition-transform ${qrOpen ? "rotate-180" : ""}`} />
            Present from another wallet
          </button>
        )}
        {resolved && (
          <Reveal show={qrOpen} className="space-y-2 pt-3">
            <button
              type="button"
              title="Hide"
              onClick={() => setQrOpen(false)}
              className="mx-auto block cursor-zoom-out rounded-md bg-white p-3"
            >
              <QRCode value={resolved.uri} size={300} />
            </button>
            <CopyUri uri={resolved.uri} />
          </Reveal>
        )}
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
