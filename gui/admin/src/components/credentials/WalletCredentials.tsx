// TODO: move to @eunomia/ui (ymir/ui), replacing WalletCredentialsView. Copy of that view whose
// cards open a CredentialView. Duplicated in heimdall/react and ds-agent/gui/admin under
// src/components/credentials: keep both copies identical until then.
import React, { useEffect, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  ArrowRight,
  Building2,
  Calendar,
  Check,
  ChevronDown,
  ChevronUp,
  FileJson,
  Fingerprint,
  Globe,
  Loader2,
  QrCode,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  Trash2,
} from "lucide-react";
import { toast } from "sonner";
import {
  Badge,
  Button,
  DATE_FORMAT,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FormatDate,
  Input,
  PageSection,
  Skeleton,
  cn,
  customInstance,
  useLink,
} from "@eunomia/ui";
import { CredentialStatusBadge, CredentialView } from "./CredentialView";
import { type CredentialStatus, statusEntries, useStatusLists } from "./credentialStatus";

export interface WalletVcRecord {
  id: string;
  added_on?: string | null;
  addedOn?: string | null;
  valid_until?: string | null;
  parsed_document?: {
    type?: string[];
    issuer?: { name?: string; id?: string };
    validUntil?: string;
    expirationDate?: string;
    [key: string]: unknown;
  };
  [key: string]: unknown;
}

interface VcsResponse {
  status: number;
  data: WalletVcRecord[];
}

const REGISTRATION_TYPES = [
  "gx:EORI",
  "gx:EUID",
  "gx:LeiCode",
  "gx:LocalRegistrationNumber",
  "gx:TaxID",
  "gx:VatID",
  // Spellings of credentials issued before the Gaia-X names.
  "gx:Eori",
  "gx:Euid",
  "gx:TaxId",
  "gx:VatId",
  "Eori",
  "TaxId",
  "VatId",
];
const LEGAL_PERSON_TYPES = ["gx:LegalPerson", "LegalPerson"];
const TC_TYPES = ["gx:Issuer"];
const LABEL_TYPES = [
  "gx:LabelCredential",
  "LabelCredential",
  "gx:ParticipantComplianceCredential",
];

const RECOMMENDED_REGISTRATION_VC = "gx_VatID_jwt_vc_json";
const RECOMMENDED_COMPLIANCE_VC = "gx_LabelCredential_jwt_vc_json";

function vcHasAny(vcs: WalletVcRecord[], targets: string[]): boolean {
  return vcs.some((vc) => {
    const types: string[] = vc.parsed_document?.type || [];
    return types.some((t) => targets.includes(t));
  });
}

export interface WalletCredentialsProps {
  /** Whether to show the Gaia-X 4-step compliance pipeline; defaults to true */
  showGaiaCompliance?: boolean;
  /** Route builder for requesting a VC from an authority; defaults to `/authority/new?recommended=...` */
  requestVcHref?: (recommended: string) => string;
}

export function WalletCredentials({
  showGaiaCompliance = true,
  requestVcHref = (rec) => `/authority/new?recommended=${encodeURIComponent(rec)}`,
}: WalletCredentialsProps = {}) {
  const queryClient = useQueryClient();
  const {
    data: response,
    isLoading,
    error,
  } = useQuery({
    queryKey: ["wallet-vcs-custom"],
    queryFn: () => customInstance<VcsResponse>("/wallet/vcs", { method: "GET" }),
  });

  const [isGenerating, setIsGenerating] = useState(false);
  const [complianceOpen, setComplianceOpen] = useState(false);
  const refreshWallet = () => queryClient.invalidateQueries({ queryKey: ["wallet-vcs-custom"] });

  const credentials = response?.status === 200 ? response.data : [];
  const entries = credentials.map((vc) => statusEntries(vc.parsed_document));
  const { statusOf } = useStatusLists(entries.flat().map((entry) => entry.url));

  const hasRegistration = vcHasAny(credentials, REGISTRATION_TYPES);
  const hasLegalPerson = vcHasAny(credentials, LEGAL_PERSON_TYPES);
  const hasTermsAndConditions = vcHasAny(credentials, TC_TYPES);
  const hasLabel = vcHasAny(credentials, LABEL_TYPES);

  const step: 1 | 2 | 3 | 4 = hasLabel
    ? 4
    : hasRegistration && hasLegalPerson && hasTermsAndConditions
      ? 3
      : hasRegistration
        ? 2
        : 1;

  const handleGenerateGaia = async () => {
    setIsGenerating(true);
    try {
      await customInstance("/gaia/generate", { method: "POST" });
      toast.success("Gaia-X self-issued credentials generated");
      await queryClient.invalidateQueries({ queryKey: ["wallet-vcs-custom"] });
    } catch (err) {
      const msg = err instanceof Error ? err.message : "Failed to generate Gaia-X credentials";
      toast.error(msg);
    } finally {
      setIsGenerating(false);
    }
  };

  const handleDeleteVc = async (id: string) => {
    try {
      await customInstance(`/wallet/credential/${encodeURIComponent(id)}`, { method: "DELETE" });
      toast.success("Credential deleted");
      await queryClient.invalidateQueries({ queryKey: ["wallet-vcs-custom"] });
    } catch (err) {
      const msg = err instanceof Error ? err.message : "Failed to delete credential";
      toast.error(msg);
    }
  };

  if (isLoading) {
    return (
      <PageSection title="Verifiable Credentials">
        <div className="grid grid-cols-1 md:grid-cols-2 gap-6">
          <Skeleton className="h-48 w-full rounded-xl" />
          <Skeleton className="h-48 w-full rounded-xl" />
        </div>
      </PageSection>
    );
  }

  if (error) {
    return (
      <div className="flex flex-col items-center justify-center py-20 text-destructive font-mono text-xs">
        <ShieldAlert className="h-8 w-8 mb-2" />
        Error loading credentials
      </div>
    );
  }

  return (
    <div className="space-y-8 pb-20">
      {showGaiaCompliance && (
        <PageSection title="Gaia-X Compliance">
          <StepTrail step={step} />
          <ComplianceStepCard
            step={step}
            isGenerating={isGenerating}
            onGenerate={handleGenerateGaia}
            onRequestCompliance={() => setComplianceOpen(true)}
            requestVcHref={requestVcHref}
            flags={{ hasRegistration, hasLegalPerson, hasTermsAndConditions, hasLabel }}
          />
          <ComplianceDialog
            open={complianceOpen}
            onClose={() => setComplianceOpen(false)}
            eunomiaHref={requestVcHref(RECOMMENDED_COMPLIANCE_VC)}
            onReceived={refreshWallet}
          />
        </PageSection>
      )}

      <PageSection title="Verifiable Credentials">
        {credentials.length === 0 ? (
          <div className="flex flex-col items-center justify-center py-20 text-muted-foreground border border-dashed border-ink/10 rounded-2xl bg-ink/2">
            <ShieldAlert className="h-12 w-12 opacity-10 mb-4" />
            <p className="text-sm font-medium">No credentials found in this wallet.</p>
            <p className="text-xs opacity-60">Your claimed credentials will appear here.</p>
          </div>
        ) : (
          <div className="grid grid-cols-1 gap-6">
            {credentials.map((vc, idx) => (
              <CredentialCard
                key={vc.id || idx}
                vc={vc}
                status={statusOf(entries[idx], "As published by the issuer in its status lists.")}
                onDelete={handleDeleteVc}
              />
            ))}
          </div>
        )}
      </PageSection>
    </div>
  );
}

const CredentialCard = ({
  vc,
  status,
  onDelete,
}: {
  vc: WalletVcRecord;
  status: CredentialStatus;
  onDelete: (id: string) => Promise<void>;
}) => {
  const [isExpanded, setIsExpanded] = useState(false);
  const [isDeleting, setIsDeleting] = useState(false);
  const parsed = vc.parsed_document || {};
  const issuerName = parsed.issuer?.name || parsed.issuer?.id || "Unknown Issuer";
  const types = (parsed.type || []).filter((t: string) => t !== "VerifiableCredential");
  const displayType = types.length > 0 ? types[types.length - 1] : "Credential";

  const addedRaw = vc.added_on ?? vc.addedOn ?? null;
  const addedDate = <FormatDate date={addedRaw} format={DATE_FORMAT} />;
  const validRaw = vc.valid_until ?? parsed.validUntil ?? parsed.expirationDate;
  const validUntil = validRaw ? <FormatDate date={validRaw} format={DATE_FORMAT} /> : "Never";

  const handleDelete = async (e: React.MouseEvent) => {
    e.stopPropagation();
    setIsDeleting(true);
    await onDelete(vc.id);
    setIsDeleting(false);
  };

  return (
    <div
      className={cn(
        "group relative overflow-hidden bg-ink/[0.03] border border-ink/10 rounded-2xl transition-all duration-300",
        isExpanded
          ? "border-primary/40 bg-ink/[0.06] ring-1 ring-primary/20"
          : "hover:border-ink/20 hover:bg-ink/[0.05]",
      )}
    >
      <div
        onClick={() => setIsExpanded(!isExpanded)}
        className="cursor-pointer p-6 flex flex-col md:flex-row md:items-center justify-between gap-4"
      >
        <div className="flex items-start gap-4">
          <div
            className={cn(
              "p-3 rounded-xl transition-colors duration-300",
              isExpanded
                ? "bg-primary/20 text-primary"
                : "bg-ink/5 text-muted-foreground group-hover:bg-ink/10",
            )}
          >
            <Fingerprint className="h-6 w-6" />
          </div>
          <div className="space-y-1">
            <div className="flex items-center gap-2">
              <h4 className="font-bold text-lg tracking-tight">{displayType}</h4>
              <CredentialStatusBadge status={status} />
              {types.length > 1 && (
                <Badge variant="info" className="text-xs h-4 py-0 font-mono opacity-60">
                  +{types.length - 1} more
                </Badge>
              )}
            </div>
            <div className="flex flex-wrap items-center gap-y-1 gap-x-4 text-sm text-muted-foreground/80">
              <span className="flex items-center gap-1.5">
                <Building2 className="h-3.5 w-3.5 opacity-60" />
                {issuerName}
              </span>
              <span className="flex items-center gap-1.5 font-mono text-xs opacity-60">
                ID: {vc.id?.substring(0, 16)}...
              </span>
            </div>
          </div>
        </div>

        <div className="flex items-center justify-between md:justify-end gap-6 border-t md:border-t-0 pt-4 md:pt-0 border-ink/5">
          <div className="flex items-center gap-4 text-xs text-muted-foreground/60">
            <div className="flex flex-col items-end">
              <span className="uppercase text-xs font-bold tracking-widest opacity-40">Added</span>
              <span className="flex items-center gap-1 mt-0.5">
                <Calendar className="h-3 w-3" />
                {addedDate}
              </span>
            </div>
            <div className="flex flex-col items-end">
              <span className="uppercase text-xs font-bold tracking-widest opacity-40">
                Expires
              </span>
              <span className="flex items-center gap-1 mt-0.5">
                <ShieldCheck className="h-3 w-3" />
                {validUntil}
              </span>
            </div>
          </div>
          <div className="text-muted-foreground/40 group-hover:text-primary/60 transition-colors">
            {isExpanded ? <ChevronUp className="h-5 w-5" /> : <ChevronDown className="h-5 w-5" />}
          </div>
        </div>
      </div>

      <div
        className={cn(
          "grid transition-all duration-500 ease-in-out",
          isExpanded ? "grid-rows-[1fr] border-t border-ink/10" : "grid-rows-[0fr]",
        )}
      >
        <div className="overflow-hidden">
          <div className="p-6 space-y-4">
            <div className="flex items-center justify-between">
              <span className="text-xs font-bold uppercase tracking-widest text-primary/60 flex items-center gap-2">
                <FileJson className="h-3 w-3" />
                Credential
              </span>
              <div className="flex items-center gap-2">
                <Button
                  variant="ghost"
                  size="sm"
                  className="h-7 text-xs font-mono hover:bg-destructive/10 hover:text-destructive"
                  onClick={handleDelete}
                  disabled={isDeleting}
                >
                  {isDeleting ? (
                    <Loader2 className="h-3 w-3 mr-1 animate-spin" />
                  ) : (
                    <Trash2 className="h-3 w-3 mr-1" />
                  )}
                  Delete
                </Button>
                <Button
                  variant="ghost"
                  size="sm"
                  className="h-7 text-xs font-mono hover:bg-primary/10 hover:text-primary"
                  onClick={(e) => {
                    e.stopPropagation();
                    navigator.clipboard.writeText(JSON.stringify(vc, null, 2));
                  }}
                >
                  Copy JSON
                </Button>
              </div>
            </div>
            <CredentialView document={vc.parsed_document} status={status} />
          </div>
        </div>
      </div>
    </div>
  );
};

interface ComplianceFlags {
  hasRegistration: boolean;
  hasLegalPerson: boolean;
  hasTermsAndConditions: boolean;
  hasLabel: boolean;
}

const ComplianceStepCard = ({
  step,
  isGenerating,
  onGenerate,
  onRequestCompliance,
  requestVcHref,
  flags,
}: {
  step: 1 | 2 | 3 | 4;
  isGenerating: boolean;
  onGenerate: () => void;
  onRequestCompliance: () => void;
  requestVcHref: (recommended: string) => string;
  flags: ComplianceFlags;
}) => {
  const wrapper = cn(
    "relative overflow-hidden p-6 rounded-2xl border transition-all duration-300",
    step === 4
      ? "bg-green-500/10 border-green-500/20 shadow-lg"
      : step === 1
        ? "bg-ink/2 border-ink/5 opacity-90"
        : "bg-primary/5 border-primary/20 shadow-lg shadow-primary/5",
  );

  return (
    <div className={wrapper}>
      <div className="flex flex-col md:flex-row md:items-center justify-between gap-6">
        <div className="space-y-2">
          <div className="flex items-center gap-2">
            <ShieldCheck
              className={cn(
                "h-5 w-5",
                step === 4
                  ? "text-green-500"
                  : step === 1
                    ? "text-muted-foreground"
                    : "text-primary",
              )}
            />
            <h3 className="font-semibold text-lg">{stepTitle(step)}</h3>
            <Badge variant="info" className="font-mono text-xs">
              Step {step} of 4
            </Badge>
          </div>
          <p className="text-sm text-muted-foreground max-w-xl">{stepDescription(step)}</p>
        </div>

        <StepCta
          step={step}
          isGenerating={isGenerating}
          onGenerate={onGenerate}
          onRequestCompliance={onRequestCompliance}
          requestVcHref={requestVcHref}
        />
      </div>

      {step === 1 && (
        <Hint
          tone="amber"
          text="Request a registration credential (VatID, TaxID or LeiCode) from a legal authority."
        />
      )}
      {step === 2 && !flags.hasLegalPerson && !flags.hasTermsAndConditions && (
        <Hint
          tone="primary"
          text="The wallet will self-issue gx:LegalPerson and gx:Issuer (Gaia-X terms) on top of your registration credential."
        />
      )}
      {step === 3 && (
        <Hint
          tone="primary"
          text="Ask a clearing house, ours or a Gaia-X one, to issue a compliance credential over your self-attested data."
        />
      )}
    </div>
  );
};

const StepCta = ({
  step,
  isGenerating,
  onGenerate,
  onRequestCompliance,
  requestVcHref,
}: {
  step: 1 | 2 | 3 | 4;
  isGenerating: boolean;
  onGenerate: () => void;
  onRequestCompliance: () => void;
  requestVcHref: (recommended: string) => string;
}) => {
  const Link = useLink();
  if (step === 1) {
    return (
      <Link to={requestVcHref(RECOMMENDED_REGISTRATION_VC)}>
        <Button className="md:min-w-[220px]">
          Request VC
          <ArrowRight className="ml-2 h-4 w-4" />
        </Button>
      </Link>
    );
  }
  if (step === 2) {
    return (
      <Button disabled={isGenerating} onClick={onGenerate} className="md:min-w-[220px]">
        {isGenerating ? (
          <>
            <Loader2 className="mr-2 h-4 w-4 animate-spin" />
            Generating...
          </>
        ) : (
          <>
            <Sparkles className="mr-2 h-4 w-4" />
            Auto-generate VCs
          </>
        )}
      </Button>
    );
  }
  if (step === 3) {
    return (
      <Button className="md:min-w-[220px]" onClick={onRequestCompliance}>
        Request Compliance
        <ArrowRight className="ml-2 h-4 w-4" />
      </Button>
    );
  }
  return (
    <Button variant="outline" disabled className="md:min-w-[220px]">
      <Check className="mr-2 h-4 w-4 text-green-500" />
      Compliance Active
    </Button>
  );
};

type ComplianceChannel = "eunomia" | "direct" | "dispatcher";

const CHANNELS: Array<{
  id: ComplianceChannel;
  icon: React.ElementType;
  title: string;
  text: string;
}> = [
  {
    id: "eunomia",
    icon: Building2,
    title: "EUNOMIA clearing house",
    text: "Heimdall, through a GNAP request.",
  },
  {
    id: "direct",
    icon: Globe,
    title: "Gaia-X compliance service",
    text: "A POST of your credentials, such as Loire's standard compliance.",
  },
  {
    id: "dispatcher",
    icon: QrCode,
    title: "Gaia-X Dispatcher",
    text: "The wallet flow: paste the openid4vp:// request the Dispatcher shows.",
  },
];

/** A Gaia-X compliance service that a known authority advertises in its DID document. */
type GaiaService = { name: string; endpoint: string };

/** `host.docker.internal` does not resolve in the browser; it fetches through 127.0.0.1. */
const browserHost = (url: string): string =>
  url.replace(/(^https?:\/\/)host\.docker\.internal/, "$1127.0.0.1");

/** The `GaiaXCompliance` services in the DID documents of the known authorities. */
async function discoverGaiaServices(): Promise<GaiaService[]> {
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

/** Where to get the compliance credential: our clearing house, or a Gaia-X one by POST or OID. */
const ComplianceDialog = ({
  open,
  onClose,
  eunomiaHref,
  onReceived,
}: {
  open: boolean;
  onClose: () => void;
  eunomiaHref: string;
  onReceived: () => Promise<unknown>;
}) => {
  const Link = useLink();
  const [channel, setChannel] = useState<ComplianceChannel>("eunomia");
  const [url, setUrl] = useState("");
  const [vcid, setVcid] = useState("");
  const [uri, setUri] = useState("");
  const [isSending, setIsSending] = useState(false);
  const { data: gaiaServices = [] } = useQuery({
    queryKey: ["gaia-compliance-services"],
    queryFn: discoverGaiaServices,
    enabled: open && channel === "direct",
    staleTime: 60_000,
  });
  useEffect(() => {
    if (url === "" && gaiaServices.length > 0) setUrl(gaiaServices[0].endpoint);
  }, [gaiaServices, url]);

  const ready =
    channel === "direct" ? url.trim() !== "" : channel === "dispatcher" ? uri.trim() !== "" : true;

  const send = async () => {
    setIsSending(true);
    try {
      if (channel === "direct") {
        await customInstance("/gaia/compliance", {
          method: "POST",
          data: { url: url.trim(), vcid: vcid.trim() || undefined },
        });
        toast.success("Compliance credential received");
      } else {
        const res = await customInstance<{
          status: number;
          data: { received: boolean; redirect_uri?: string };
        }>("/gaia/dispatcher", { method: "POST", data: { uri: uri.trim() } });
        if (res.data?.received) {
          toast.success("Compliance credential received");
        } else if (res.data?.redirect_uri) {
          toast.info(`Presented. The Dispatcher continues at ${res.data.redirect_uri}`);
        } else {
          toast.info("Presented. The Dispatcher sent no credential offer");
        }
      }
      await onReceived();
      onClose();
    } catch (err) {
      toast.error(err instanceof Error ? err.message : "The compliance request failed");
    } finally {
      setIsSending(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={(isOpen) => !isOpen && onClose()}>
      <DialogContent className="max-w-lg">
        <DialogHeader>
          <DialogTitle>Request compliance</DialogTitle>
          <DialogDescription>
            Your legal person, terms and registration number go to the clearing house you choose.
          </DialogDescription>
        </DialogHeader>

        <div className="grid gap-2 py-2">
          {CHANNELS.map(({ id, icon: Icon, title, text }) => (
            <button
              key={id}
              type="button"
              onClick={() => setChannel(id)}
              className={cn(
                "flex items-start gap-3 rounded-xl border p-3 text-left transition-colors",
                channel === id ? "border-primary bg-primary/5" : "border-ink/10 hover:bg-ink/5",
              )}
            >
              <Icon className="mt-0.5 h-4 w-4 shrink-0 text-primary" />
              <div>
                <p className="text-sm font-medium">{title}</p>
                <p className="text-xs text-muted-foreground">{text}</p>
              </div>
            </button>
          ))}
        </div>

        {channel === "direct" && (
          <div className="flex flex-col gap-3">
            <div className="flex flex-col gap-1.5">
              <label className="text-xs font-semibold uppercase tracking-wider text-muted-foreground">
                Compliance service URL
              </label>
              <Input
                value={url}
                onChange={(e) => setUrl(e.target.value)}
                placeholder="https://compliance.lab.gaia-x.eu/main/api/credential-offers/standard-compliance"
              />
              {gaiaServices.length > 0 && (
                <div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
                  Advertised by
                  {gaiaServices.map((s) => (
                    <button
                      key={s.endpoint}
                      type="button"
                      onClick={() => setUrl(s.endpoint)}
                      className={cn(
                        "rounded-full border px-2 py-0.5 transition-colors",
                        url === s.endpoint ? "border-primary text-primary" : "border-ink/10 hover:bg-ink/5",
                      )}
                    >
                      {s.name}
                    </button>
                  ))}
                </div>
              )}
            </div>
            <div className="flex flex-col gap-1.5">
              <label className="text-xs font-semibold uppercase tracking-wider text-muted-foreground">
                Credential id (optional)
              </label>
              <Input
                value={vcid}
                onChange={(e) => setVcid(e.target.value)}
                placeholder="A new urn:uuid: when empty"
              />
            </div>
          </div>
        )}
        {channel === "dispatcher" && (
          <div className="flex flex-col gap-1.5">
            <label className="text-xs font-semibold uppercase tracking-wider text-muted-foreground">
              Presentation request
            </label>
            <Input
              value={uri}
              onChange={(e) => setUri(e.target.value)}
              placeholder="openid4vp://?client_id=...&request_uri=..."
            />
          </div>
        )}

        <DialogFooter>
          <Button variant="outline" onClick={onClose} disabled={isSending}>
            Cancel
          </Button>
          {channel === "eunomia" ? (
            <Link to={eunomiaHref}>
              <Button>
                Continue
                <ArrowRight className="ml-2 h-4 w-4" />
              </Button>
            </Link>
          ) : (
            <Button onClick={send} disabled={!ready || isSending}>
              {isSending ? (
                <>
                  <Loader2 className="mr-2 h-4 w-4 animate-spin" />
                  Sending...
                </>
              ) : (
                "Request"
              )}
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
};

function stepTitle(step: 1 | 2 | 3 | 4) {
  switch (step) {
    case 1:
      return "Get your legal identity credential";
    case 2:
      return "Self-issue Gaia-X base credentials";
    case 3:
      return "Request the compliance credential";
    case 4:
      return "You are Gaia-X compliant";
  }
}

function stepDescription(step: 1 | 2 | 3 | 4) {
  switch (step) {
    case 1:
      return "Pick a registration credential (VatID, TaxID, LEI, EORI, ...) from a trusted authority. This anchors your legal identity.";
    case 2:
      return "Generate self-signed gx:LegalPerson and gx:Issuer (Gaia-X terms) credentials linked to your registration credential.";
    case 3:
      return "Submit your credentials to a Gaia-X Clearing House to receive your LabelCredential.";
    case 4:
      return "Your wallet holds a valid Gaia-X LabelCredential and is ready to participate in Gaia-X data spaces.";
  }
}

const Hint = ({ tone, text }: { tone: "amber" | "primary"; text: string }) => {
  const cls =
    tone === "amber"
      ? "bg-warn-500/10 border-warn-500/30 text-warn-700 dark:text-warn-300"
      : "bg-primary/10 border-primary/20 text-primary";
  return (
    <div className={cn("mt-4 p-3 rounded-lg text-sm flex items-center gap-2 border", cls)}>
      <ShieldAlert className="h-4 w-4 shrink-0" />
      {text}
    </div>
  );
};

const StepTrail = ({ step }: { step: 1 | 2 | 3 | 4 }) => {
  const items: { n: 1 | 2 | 3 | 4; label: string }[] = [
    { n: 1, label: "Registration" },
    { n: 2, label: "Self-issued" },
    { n: 3, label: "Compliance" },
    { n: 4, label: "Compliant" },
  ];
  return (
    <div className="mb-3 flex items-center gap-2">
      {items.map((it, idx) => {
        const done = it.n < step;
        const current = it.n === step;
        return (
          <div key={it.n} className="flex items-center gap-2">
            <div
              className={cn(
                "h-6 w-6 rounded-full flex items-center justify-center text-xs font-bold border",
                done
                  ? "bg-green-500/20 border-green-500/40 text-green-500"
                  : current
                    ? "bg-primary/20 border-primary/40 text-primary"
                    : "bg-ink/5 border-ink/10 text-muted-foreground",
              )}
            >
              {done ? <Check className="h-3 w-3" /> : it.n}
            </div>
            <span
              className={cn(
                "text-xs uppercase tracking-widest",
                current ? "text-primary font-bold" : "text-muted-foreground",
              )}
            >
              {it.label}
            </span>
            {idx < items.length - 1 && <div className="h-px w-6 bg-ink/10" aria-hidden />}
          </div>
        );
      })}
    </div>
  );
};
