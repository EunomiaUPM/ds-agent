import {
  AlertTriangle,
  Check,
  CheckCircle2,
  ChevronDown,
  Circle,
  IdCard,
  Loader2,
  ShieldAlert,
  ShieldCheck,
  ShieldQuestion,
  ShieldX,
  X,
  type LucideIcon,
} from "lucide-react";
import { Fragment, useEffect, useState } from "react";
import QRCode from "react-qr-code";
import { Button, getFriendlyVCType } from "@eunomia/ui";
import { CopyUri } from "shared/src/components/ui/copy-uri";
import { FormatDid } from "shared/src/components/ui/format-did";
import { Hint } from "shared/src/components/ui/hint";
import { Reveal } from "shared/src/components/ui/reveal";
import { outcomeFailure, reportOutcome } from "shared/src/data/agentOutcome";
import {
  answerPending,
  type Choice,
  type DispatcherOutcome,
  presentToDispatcher,
  resolveDispatcher,
  resolvePending,
  type ResolvedPresentation,
  type VerifierCheck,
} from "shared/src/data/presentation";
import {
  type PresentationChoiceState,
  usePresentationChoice,
} from "shared/src/hooks/usePresentationChoice";
import { blocks, lacks, requestedCredentials, type Way } from "shared/src/lib/presentation";

/** The types of a way, each marked held or missing. */
const WayTypes = ({ way }: { way: Way }) => (
  <span className="flex flex-wrap items-center gap-1">
    {way.types.map((type, k) => {
      const missing = way.missing.includes(type);
      return (
        <Fragment key={type}>
          {k > 0 && <span className="text-muted-foreground">+</span>}
          <span
            className={`inline-flex items-center gap-1 ${missing ? "text-muted-foreground" : ""}`}
          >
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
        : `border border-line ${onPick ? "hover:bg-surface-2" : "cursor-default"}`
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
const Unusable = ({
  ways,
  first,
  open: unfolded,
}: {
  ways: Way[];
  first: number;
  open: boolean;
}) => {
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
  signed: {
    label: "Signed request",
    help: "The request is signed with the DID below. There is no participant to check it against: make sure it is who you expect.",
    tone: "text-brand-sky",
    Icon: ShieldCheck,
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
        {(verifier.state === "signed" || verifier.state === "mismatch") && (
          <>
            Signed by <FormatDid did={verifier.did} />
          </>
        )}
        {verifier.state === "untrusted" && verifier.reason}
      </p>
    </div>
  );
};

/** Who asks for the presentation and which credentials it would see, to review and choose, with
 *  the request as a QR for another wallet. */
export const PresentationReview = ({
  resolved,
  nick,
  review,
}: {
  resolved: ResolvedPresentation;
  nick: string;
  review: PresentationChoiceState;
}) => {
  const [qrOpen, setQrOpen] = useState(false);
  const { entries, picked, pick, reviewing, setReviewing } = review;
  const credentials = requestedCredentials(resolved);
  return (
    <>
      <section className="space-y-3 rounded-lg border border-line p-3">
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
                        className="flex items-center justify-between gap-2 rounded-md border border-line px-2 py-1.5"
                      >
                        <WayTypes way={entry.ways[0]} />
                        <span className="shrink-0 text-muted-foreground">
                          {lacks(entry.ways[0]) ?? "Required"}
                        </span>
                      </div>
                    ) : (
                      <div key={i} className="space-y-1.5 rounded-md border border-line p-2">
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
                              ? "flex w-full flex-wrap items-center gap-1 rounded-md border border-line p-1"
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
      <button
        type="button"
        onClick={() => setQrOpen((open) => !open)}
        className="mt-2 flex items-center gap-1 text-xs text-muted-foreground hover:text-foreground"
      >
        <ChevronDown className={`h-3.5 w-3.5 transition-transform ${qrOpen ? "rotate-180" : ""}`} />
        Present from another wallet
      </button>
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
    </>
  );
};

/** A presentation request to review and answer: read by `resolve` (again when `requestKey`
 *  changes), presented with the holder's choice by `present`, refused by `refuse` if given. */
const AnswerPresentation = ({
  requestKey,
  nick,
  resolve,
  present,
  refuse,
}: {
  requestKey: string;
  nick: string;
  resolve: () => Promise<ResolvedPresentation | null>;
  /** The failure to show, if any. */
  present: (choice?: Choice) => Promise<string | null>;
  refuse?: () => Promise<string | null>;
}) => {
  const [resolved, setResolved] = useState<ResolvedPresentation | null>(null);
  const [loading, setLoading] = useState(true);
  const [sending, setSending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const review = usePresentationChoice(resolved);

  useEffect(() => {
    setLoading(true);
    resolve()
      .then(setResolved)
      .finally(() => setLoading(false));
  }, [requestKey]);

  const answer = async (send: () => Promise<string | null>) => {
    setSending(true);
    setError(null);
    try {
      setError(await send());
    } catch (err: any) {
      setError(err?.message || "Something went wrong.");
    } finally {
      setSending(false);
    }
  };

  if (loading) {
    return <Loader2 className="h-4 w-4 animate-spin text-muted-foreground" />;
  }
  if (!resolved) {
    return <p className="text-xs text-muted-foreground">The request could not be read.</p>;
  }
  return (
    <div className="space-y-3 text-sm">
      <PresentationReview resolved={resolved} nick={nick} review={review} />
      {error && <p className="text-xs text-destructive">{error}</p>}
      <div className="flex justify-end gap-2">
        {refuse && (
          <Button size="sm" variant="ghost" onClick={() => answer(refuse)} disabled={sending}>
            Refuse
          </Button>
        )}
        <Button
          size="sm"
          onClick={() => answer(() => present(review.choice))}
          disabled={sending || blocks(resolved.verifier) || !review.presentable}
        >
          {sending ? <Loader2 className="mr-2 h-4 w-4 animate-spin" /> : null}
          Present credentials
        </Button>
      </div>
    </div>
  );
};

/** The pending presentation of a sent request, under `path` (`…/oid4vp/{id}`): resolved when
 *  shown, presented with the holder's choice or refused; `onDone` once answered. */
export const PendingPresentation = ({
  path,
  nick,
  onDone,
}: {
  path: string;
  nick: string;
  onDone?: () => void;
}) => {
  const answer = async (action: "present" | "refuse", choice?: Choice) => {
    const res = await answerPending(path, action, choice);
    reportOutcome(res);
    onDone?.();
    return outcomeFailure(res);
  };
  return (
    <AnswerPresentation
      requestKey={path}
      nick={nick}
      resolve={() => resolvePending(path)}
      present={(choice) => answer("present", choice)}
      refuse={() => answer("refuse")}
    />
  );
};

/** A Gaia-X Dispatcher's request `uri`, to review and present with the holder's choice;
 *  `onPresented` with what the Dispatcher answered. Not answering is the way to decline it. */
export const DispatcherPresentation = ({
  uri,
  onPresented,
}: {
  uri: string;
  onPresented: (outcome: DispatcherOutcome) => void | Promise<void>;
}) => (
  <AnswerPresentation
    requestKey={uri}
    nick="the Gaia-X Dispatcher"
    resolve={() => resolveDispatcher(uri)}
    present={async (choice) => {
      const res = await presentToDispatcher(uri, choice);
      // A refusal is shown in the review itself.
      const failure = outcomeFailure(res);
      if (failure) return failure;
      await onPresented(res.data);
      return null;
    }}
  />
);
