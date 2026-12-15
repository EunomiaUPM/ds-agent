// TODO: move to @eunomia/ui (ymir/ui), replacing WalletCredentialsView. Copy of that view whose
// cards open a CredentialView. Duplicated in heimdall/react and ds-agent/gui/admin under
// src/components/credentials: keep both copies identical until then.
import React, { useState } from "react";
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
import { discoverGaiaServices } from "@/data/gaia";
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
  "gx:CountryCompanyNumber",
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
const LABEL_TYPES = ["gx:LabelCredential", "LabelCredential", "gx:ParticipantComplianceCredential"];

/** What the agent answers; `customInstance` answers errors too, so a failed call throws its
 *  reason here. */
async function request<T = unknown>(
  url: string,
  options?: Parameters<typeof customInstance>[1],
): Promise<T> {
  const res = await customInstance<{ status: number; data: unknown }>(url, options);
  if (res.status < 200 || res.status >= 300) {
    const data = (res.data ?? {}) as { details?: string | null; message?: string | null };
    throw new Error(data.details || data.message || `The request failed (HTTP ${res.status})`);
  }
  return res.data as T;
}

const LOIRE_LAB =
  "https://compliance.lab.gaia-x.eu/development/api/credential-offers/standard-compliance";
const DISPATCHER_LAB = "https://compliance-dispatcher.lab.gaia-x.eu/development";

/** A compliance extension a Gaia-X Dispatcher routes to. */
type DispatcherExtension = {
  trustScope: string;
  name?: string | null;
  complianceLevels?: string[] | null;
  oid4vc: boolean;
};

const dispatcherExtensions = (url: string) =>
  request<DispatcherExtension[]>(`/gaia/dispatcher/extensions?url=${encodeURIComponent(url)}`);

const RECOMMENDED_REGISTRATION_VC = "gx_VatID_jwt_vc_json";
const RECOMMENDED_COMPLIANCE_VC = "gx_LabelCredential_jwt_vc_json";

function vcHasAny(vcs: WalletVcRecord[], targets: string[]): boolean {
  return vcs.some((vc) => {
    const types: string[] = vc.parsed_document?.type || [];
    return types.some((t) => targets.includes(t));
  });
}

/** What came of presenting to a Gaia-X Dispatcher: the credential, or where it sends the holder. */
export type DispatcherOutcome = { received: boolean; redirect_uri?: string };

export type DispatcherReviewProps = {
  uri: string;
  onPresented: (outcome: DispatcherOutcome) => Promise<void>;
};

export interface WalletCredentialsProps {
  /** Whether to show the Gaia-X 4-step compliance pipeline; defaults to true */
  showGaiaCompliance?: boolean;
  /** Reviews a Gaia-X Dispatcher's request and presents to it; without it the Dispatcher is not offered. */
  DispatcherReview?: React.ComponentType<DispatcherReviewProps>;
  /** Route builder for requesting a VC from an authority; defaults to `/authority/new?recommended=...` */
  requestVcHref?: (recommended: string) => string;
}

export function WalletCredentials({
  showGaiaCompliance = true,
  DispatcherReview,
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
  const [registrationOpen, setRegistrationOpen] = useState(false);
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
      await request("/gaia/generate", { method: "POST" });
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
      await request(`/wallet/credential/${encodeURIComponent(id)}`, { method: "DELETE" });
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
            onRequestRegistration={() => setRegistrationOpen(true)}
            flags={{ hasRegistration, hasLegalPerson, hasTermsAndConditions, hasLabel }}
          />
          <RegistrationDialog
            open={registrationOpen}
            onClose={() => setRegistrationOpen(false)}
            eunomiaHref={requestVcHref(RECOMMENDED_REGISTRATION_VC)}
            onReceived={refreshWallet}
          />
          <ComplianceDialog
            open={complianceOpen}
            onClose={() => setComplianceOpen(false)}
            eunomiaHref={requestVcHref(RECOMMENDED_COMPLIANCE_VC)}
            onReceived={refreshWallet}
            DispatcherReview={DispatcherReview}
          />
        </PageSection>
      )}

      <PageSection title="Verifiable Credentials">
        {credentials.length === 0 ? (
          <div className="flex flex-col items-center justify-center py-20 text-muted-foreground border border-dashed border-line rounded-2xl bg-ink/2">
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
        "group relative overflow-hidden bg-surface-2 border border-line rounded-2xl transition-all duration-300",
        isExpanded
          ? "border-primary/40 bg-surface-2 ring-1 ring-primary/20"
          : "hover:border-line-strong hover:bg-surface-2",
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
                : "bg-surface-2 text-muted-foreground group-hover:bg-surface-2",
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
            <div className="flex flex-wrap items-center gap-y-1 gap-x-4 text-sm text-foreground-300">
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

        <div className="flex items-center justify-between md:justify-end gap-6 border-t md:border-t-0 pt-4 md:pt-0 border-line">
          <div className="flex items-center gap-4 text-xs text-muted-foreground">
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
          <div className="text-muted-foreground group-hover:text-primary/60 transition-colors">
            {isExpanded ? <ChevronUp className="h-5 w-5" /> : <ChevronDown className="h-5 w-5" />}
          </div>
        </div>
      </div>

      <div
        className={cn(
          "grid transition-all duration-500 ease-in-out",
          isExpanded ? "grid-rows-[1fr] border-t border-line" : "grid-rows-[0fr]",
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
  onRequestRegistration,
  flags,
}: {
  step: 1 | 2 | 3 | 4;
  isGenerating: boolean;
  onGenerate: () => void;
  onRequestCompliance: () => void;
  onRequestRegistration: () => void;
  flags: ComplianceFlags;
}) => {
  const wrapper = cn(
    "relative overflow-hidden p-6 rounded-2xl border transition-all duration-300",
    step === 4
      ? "bg-green-500/10 border-green-500/20 shadow-lg"
      : step === 1
        ? "bg-ink/2 border-line opacity-90"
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
          onRequestRegistration={onRequestRegistration}
        />
      </div>

      {step === 1 && (
        <Hint
          tone="amber"
          text="Request a registration credential (VatID, TaxID or LeiCode) from a legal authority or a Gaia-X Notary."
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
      {step > 1 && (
        <div className="mt-4 flex flex-wrap gap-x-4 gap-y-1 text-xs text-muted-foreground">
          <MinorAction onClick={onRequestRegistration}>
            Request another registration number
          </MinorAction>
          {step >= 3 && (
            <MinorAction onClick={onGenerate} disabled={isGenerating}>
              Regenerate legal person and terms
            </MinorAction>
          )}
          {step === 4 && (
            <MinorAction onClick={onRequestCompliance}>Request compliance again</MinorAction>
          )}
        </div>
      )}
    </div>
  );
};

/** A secondary step action, as a small link. */
const MinorAction = ({
  onClick,
  disabled,
  children,
}: {
  onClick: () => void;
  disabled?: boolean;
  children: React.ReactNode;
}) => (
  <button
    type="button"
    onClick={onClick}
    disabled={disabled}
    className="underline-offset-2 hover:text-primary hover:underline disabled:opacity-50"
  >
    {children}
  </button>
);

const StepCta = ({
  step,
  isGenerating,
  onGenerate,
  onRequestCompliance,
  onRequestRegistration,
}: {
  step: 1 | 2 | 3 | 4;
  isGenerating: boolean;
  onGenerate: () => void;
  onRequestCompliance: () => void;
  onRequestRegistration: () => void;
}) => {
  if (step === 1) {
    return (
      <Button className="md:min-w-[220px]" onClick={onRequestRegistration}>
        Request VC
        <ArrowRight className="ml-2 h-4 w-4" />
      </Button>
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

type RegistrationChannel = "eunomia" | "notary";

const REGISTRATION_CHANNELS: Array<{
  id: RegistrationChannel;
  icon: React.ElementType;
  title: string;
  text: string;
}> = [
  {
    id: "eunomia",
    icon: Building2,
    title: "EUNOMIA legal authority",
    text: "Heimdall, through a GNAP request. It checks the number is yours, against your certificate.",
  },
  {
    id: "notary",
    icon: Globe,
    title: "Gaia-X Notary",
    text: "It checks the number exists (VIES, GLEIF...), not that it is yours.",
  },
];

/** The registration numbers a Gaia-X Notary checks, as named in its paths. */
const NOTARY_NUMBERS: Array<{ kind: string; label: string; placeholder: string }> = [
  { kind: "vat-id", label: "VAT ID", placeholder: "Country prefix and number, as in VIES" },
  { kind: "lei-code", label: "LEI code", placeholder: "20 characters" },
  { kind: "eori", label: "EORI", placeholder: "Country prefix and number" },
  { kind: "tax-id", label: "Tax ID", placeholder: "Tax number" },
  { kind: "country-company-number", label: "Company number", placeholder: "Company number" },
];

const NOTARY_LAB = "https://registrationnumber.notary.lab.gaia-x.eu/v2";

/** Where to get the registration number credential: our legal authority, or a Gaia-X Notary. */
const RegistrationDialog = ({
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
  const [channel, setChannel] = useState<RegistrationChannel>("eunomia");
  const [kind, setKind] = useState("vat-id");
  const [number, setNumber] = useState("");
  const [url, setUrl] = useState(NOTARY_LAB);
  const [isSending, setIsSending] = useState(false);
  const [isReadingCert, setIsReadingCert] = useState(false);
  const ready = number.trim() !== "" && url.trim() !== "";

  /** Fills the number from the organizationIdentifier of our certificate. */
  const fromCertificate = async () => {
    setIsReadingCert(true);
    try {
      const found = await request<Array<{ kind: string; number: string }>>(
        "/gaia/notary/certificate",
      );
      const match = found.find((n) => n.kind === kind) ?? found[0];
      if (!match) {
        toast.error("Your certificate has no registration number");
        return;
      }
      if (match.kind !== kind) {
        const label = NOTARY_NUMBERS.find((n) => n.kind === match.kind)?.label ?? match.kind;
        toast.info(
          `Your certificate has no ${NOTARY_NUMBERS.find((n) => n.kind === kind)?.label}; using its ${label}`,
        );
        setKind(match.kind);
      }
      setNumber(match.number);
    } catch (err) {
      toast.error(err instanceof Error ? err.message : "The certificate could not be read");
    } finally {
      setIsReadingCert(false);
    }
  };

  const send = async () => {
    setIsSending(true);
    try {
      await request("/gaia/notary", {
        method: "POST",
        data: { url: url.trim(), kind, number: number.trim() },
      });
      toast.success("Registration number credential received");
      await onReceived();
      onClose();
    } catch (err) {
      toast.error(err instanceof Error ? err.message : "The notary request failed");
    } finally {
      setIsSending(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={(isOpen) => !isOpen && onClose()}>
      <DialogContent className="max-w-lg">
        <DialogHeader>
          <DialogTitle>Request a registration number</DialogTitle>
          <DialogDescription>
            The credential that proves your company's number, from the issuer you choose.
          </DialogDescription>
        </DialogHeader>

        <div className="grid gap-2 py-2">
          {REGISTRATION_CHANNELS.map(({ id, icon: Icon, title, text }) => (
            <button
              key={id}
              type="button"
              onClick={() => setChannel(id)}
              className={cn(
                "flex items-start gap-3 rounded-xl border p-3 text-left transition-colors",
                channel === id ? "border-primary bg-primary/5" : "border-line hover:bg-surface-2",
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

        {channel === "notary" && (
          <div className="flex flex-col gap-3">
            <div className="flex flex-col gap-1.5">
              <label className="text-xs font-semibold uppercase tracking-wider text-muted-foreground">
                Number
              </label>
              <div className="flex flex-wrap gap-2 text-xs">
                {NOTARY_NUMBERS.map((n) => (
                  <button
                    key={n.kind}
                    type="button"
                    onClick={() => setKind(n.kind)}
                    className={cn(
                      "rounded-sm border px-2 py-0.5 transition-colors",
                      kind === n.kind
                        ? "border-primary text-primary"
                        : "border-line hover:bg-surface-2",
                    )}
                  >
                    {n.label}
                  </button>
                ))}
              </div>
              <Input
                value={number}
                onChange={(e) => setNumber(e.target.value)}
                placeholder={NOTARY_NUMBERS.find((n) => n.kind === kind)?.placeholder}
              />
              <div>
                <MinorAction onClick={fromCertificate} disabled={isReadingCert}>
                  From my certificate
                </MinorAction>
              </div>
            </div>
            <div className="flex flex-col gap-1.5">
              <label className="text-xs font-semibold uppercase tracking-wider text-muted-foreground">
                Notary URL
              </label>
              <Input
                value={url}
                onChange={(e) => setUrl(e.target.value)}
                placeholder={NOTARY_LAB}
              />
            </div>
          </div>
        )}

        <DialogFooter>
          <Button variant="outline" onClick={onClose} disabled={isSending}>
            Cancel
          </Button>
          {channel === "eunomia" ? (
            // eslint-disable-next-line react-hooks/static-components -- useLink returns the router's Link from context, the same component on every render.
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
    title: "Compliance service (POST)",
    text: "A POST of your credentials: Loire, a trust scope of a Dispatcher, or a clearing house your authorities advertise.",
  },
  {
    id: "dispatcher",
    icon: QrCode,
    title: "Gaia-X Dispatcher",
    text: "Choose a trust scope; the wallet answers the request the Dispatcher makes.",
  },
];

/** Where to get the compliance credential: our clearing house, or a Gaia-X one by POST or OID. */
const ComplianceDialog = ({
  open,
  onClose,
  eunomiaHref,
  onReceived,
  DispatcherReview,
}: {
  open: boolean;
  onClose: () => void;
  eunomiaHref: string;
  onReceived: () => Promise<unknown>;
  DispatcherReview?: React.ComponentType<DispatcherReviewProps>;
}) => {
  const Link = useLink();
  const [channel, setChannel] = useState<ComplianceChannel>("eunomia");
  // Empty until the user picks or types one; until then the first discovered service is used.
  const [chosenUrl, setUrl] = useState("");
  const [vcid, setVcid] = useState("");
  const [uri, setUri] = useState("");
  const [pasting, setPasting] = useState(false);
  const [dispatcherUrl, setDispatcherUrl] = useState(DISPATCHER_LAB);
  const [trustScope, setTrustScope] = useState("");
  const [level, setLevel] = useState("");
  /** The Dispatcher request under review. */
  const [reviewUri, setReviewUri] = useState<string | null>(null);
  const [isSending, setIsSending] = useState(false);
  const { data: extensions = [] } = useQuery({
    queryKey: ["dispatcher-extensions", dispatcherUrl],
    queryFn: () => dispatcherExtensions(dispatcherUrl),
    enabled: open && channel !== "eunomia" && dispatcherUrl.trim() !== "",
    staleTime: 60_000,
    retry: false,
  });
  const scope = extensions.find((e) => e.trustScope === trustScope);
  const { data: gaiaServices = [] } = useQuery({
    queryKey: ["gaia-compliance-services"],
    queryFn: discoverGaiaServices,
    enabled: open && channel === "direct",
    staleTime: 60_000,
  });
  const url = chosenUrl === "" ? (gaiaServices[0]?.endpoint ?? "") : chosenUrl;
  // A closed dialog forgets the presentation it was reviewing.
  const [wasOpen, setWasOpen] = useState(open);
  if (wasOpen !== open) {
    setWasOpen(open);
    if (!open) setReviewUri(null);
  }
  const channels = CHANNELS.filter(({ id }) => id !== "dispatcher" || DispatcherReview);

  const ready =
    channel === "direct"
      ? url.trim() !== ""
      : channel === "dispatcher"
        ? pasting
          ? uri.trim() !== ""
          : !!scope && (!scope.complianceLevels?.length || level !== "")
        : true;

  /** The Dispatcher's request for the chosen trust scope, or the one pasted. */
  const review = async () => {
    if (pasting) return setReviewUri(uri.trim());
    setIsSending(true);
    try {
      const answer = await request<{ uri: string }>("/gaia/dispatcher/authorize", {
        method: "POST",
        data: {
          url: dispatcherUrl.trim(),
          trust_scope: trustScope,
          compliance_level: level || undefined,
        },
      });
      setReviewUri(answer.uri);
    } catch (err) {
      toast.error(err instanceof Error ? err.message : "The Dispatcher did not answer");
    } finally {
      setIsSending(false);
    }
  };

  const send = async () => {
    setIsSending(true);
    try {
      await request("/gaia/compliance", {
        method: "POST",
        data: { url: url.trim(), vcid: vcid.trim() || undefined },
      });
      toast.success("Compliance credential received");
      await onReceived();
      onClose();
    } catch (err) {
      toast.error(err instanceof Error ? err.message : "The compliance request failed");
    } finally {
      setIsSending(false);
    }
  };

  const presented = async (outcome: DispatcherOutcome) => {
    if (outcome.received) {
      toast.success("Compliance credential received");
    } else if (outcome.redirect_uri) {
      toast.info(`Presented. The Dispatcher continues at ${outcome.redirect_uri}`);
    } else {
      toast.info("Presented. The Dispatcher sent no credential offer");
    }
    await onReceived();
    onClose();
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
          {channels.map(({ id, icon: Icon, title, text }) => (
            <button
              key={id}
              type="button"
              onClick={() => setChannel(id)}
              className={cn(
                "flex items-start gap-3 rounded-xl border p-3 text-left transition-colors",
                channel === id ? "border-primary bg-primary/5" : "border-line hover:bg-surface-2",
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
                        "rounded-sm border px-2 py-0.5 transition-colors",
                        url === s.endpoint
                          ? "border-primary text-primary"
                          : "border-line hover:bg-surface-2",
                      )}
                    >
                      {s.name}
                    </button>
                  ))}
                </div>
              )}
              <div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
                Gaia-X lab
                {[
                  { name: "Loire", endpoint: LOIRE_LAB },
                  ...extensions.map((e) => ({
                    name: `Dispatcher · ${e.name ?? e.trustScope}`,
                    endpoint:
                      `${DISPATCHER_LAB}/api/ecosystem-compliance/${e.trustScope}` +
                      (e.complianceLevels?.length
                        ? `?complianceLevel=${e.complianceLevels[0]}`
                        : ""),
                  })),
                ].map((s) => (
                  <button
                    key={s.endpoint}
                    type="button"
                    onClick={() => setUrl(s.endpoint)}
                    className={cn(
                      "rounded-sm border px-2 py-0.5 transition-colors",
                      url === s.endpoint
                        ? "border-primary text-primary"
                        : "border-line hover:bg-surface-2",
                    )}
                  >
                    {s.name}
                  </button>
                ))}
              </div>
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
        {channel === "dispatcher" && DispatcherReview && (
          <div className="flex flex-col gap-3">
            {pasting ? (
              <div className="flex flex-col gap-1.5">
                <label className="text-xs font-semibold uppercase tracking-wider text-muted-foreground">
                  Presentation request
                </label>
                <Input
                  value={uri}
                  onChange={(e) => {
                    setUri(e.target.value);
                    setReviewUri(null);
                  }}
                  placeholder="openid4vp://?client_id=...&request_uri=..."
                />
              </div>
            ) : (
              <>
                <div className="flex flex-col gap-1.5">
                  <label className="text-xs font-semibold uppercase tracking-wider text-muted-foreground">
                    Dispatcher URL
                  </label>
                  <Input
                    value={dispatcherUrl}
                    onChange={(e) => {
                      setDispatcherUrl(e.target.value);
                      setTrustScope("");
                      setReviewUri(null);
                    }}
                    placeholder={DISPATCHER_LAB}
                  />
                </div>
                <div className="flex flex-col gap-1.5">
                  <label className="text-xs font-semibold uppercase tracking-wider text-muted-foreground">
                    Trust scope
                  </label>
                  <div className="flex flex-wrap gap-2 text-xs">
                    {extensions
                      .filter((e) => e.oid4vc)
                      .map((e) => (
                        <button
                          key={e.trustScope}
                          type="button"
                          onClick={() => {
                            setTrustScope(e.trustScope);
                            setLevel(e.complianceLevels?.[0] ?? "");
                            setReviewUri(null);
                          }}
                          className={cn(
                            "rounded-sm border px-2 py-0.5 transition-colors",
                            trustScope === e.trustScope
                              ? "border-primary text-primary"
                              : "border-line hover:bg-surface-2",
                          )}
                        >
                          {e.name ?? e.trustScope}
                        </button>
                      ))}
                    {extensions.length === 0 && (
                      <span className="text-muted-foreground">
                        No trust scopes from this Dispatcher.
                      </span>
                    )}
                  </div>
                  {!!scope?.complianceLevels?.length && (
                    <div className="flex flex-wrap gap-2 text-xs">
                      {scope.complianceLevels.map((l) => (
                        <button
                          key={l}
                          type="button"
                          onClick={() => {
                            setLevel(l);
                            setReviewUri(null);
                          }}
                          className={cn(
                            "rounded-sm border px-2 py-0.5 transition-colors",
                            level === l
                              ? "border-primary text-primary"
                              : "border-line hover:bg-surface-2",
                          )}
                        >
                          {l}
                        </button>
                      ))}
                    </div>
                  )}
                </div>
              </>
            )}
            <button
              type="button"
              onClick={() => {
                setPasting(!pasting);
                setReviewUri(null);
              }}
              className="self-start text-xs text-muted-foreground underline-offset-2 hover:text-primary hover:underline"
            >
              {pasting ? "Choose a trust scope instead" : "Paste a request instead"}
            </button>
            {reviewUri && <DispatcherReview uri={reviewUri} onPresented={presented} />}
          </div>
        )}

        <DialogFooter>
          <Button variant="outline" onClick={onClose} disabled={isSending}>
            Cancel
          </Button>
          {channel === "eunomia" ? (
            // eslint-disable-next-line react-hooks/static-components -- useLink returns the router's Link from context, the same component on every render.
            <Link to={eunomiaHref}>
              <Button>
                Continue
                <ArrowRight className="ml-2 h-4 w-4" />
              </Button>
            </Link>
          ) : channel === "dispatcher" ? (
            !reviewUri && (
              <Button onClick={review} disabled={!ready || isSending}>
                {isSending ? <Loader2 className="mr-2 h-4 w-4 animate-spin" /> : null}
                Review
              </Button>
            )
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
                    : "bg-surface-2 border-line text-muted-foreground",
              )}
            >
              {done ? <Check className="h-3 w-3" /> : it.n}
            </div>
            <span
              className={cn(
                "text-xs",
                current ? "font-semibold text-text" : "text-muted-foreground",
              )}
            >
              {it.label}
            </span>
            {idx < items.length - 1 && <div className="h-px w-6 bg-surface-2" aria-hidden />}
          </div>
        );
      })}
    </div>
  );
};
