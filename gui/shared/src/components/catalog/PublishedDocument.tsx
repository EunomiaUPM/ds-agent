import { Button, getApiGatewayBase } from "@eunomia/ui";
import { ExternalLink } from "lucide-react";
import type { AgreementDto } from "../../data/orval/model";
import type { CatalogProfile } from "../../data/catalogExchange";
import { getGetCatalogInProfileUrl } from "../../data/orval/catalog-exchange/catalog-exchange";

// Keep URNs readable while preventing identifiers from changing the path or query.
const segment = (id: string) => encodeURIComponent(id).replace(/%3A/gi, ":");

type Agreement = Pick<AgreementDto, "id" | "state"> &
  Partial<Pick<AgreementDto, "published" | "visibility">>;

export function agreementUrl(agreement: Agreement, gateway = getApiGatewayBase()) {
  // Older providers use visibility. An explicit publication flag always takes precedence.
  const published = "published" in agreement ? agreement.published === true : agreement.visibility === "Public";
  if (!agreement.id || agreement.state !== "ACTIVE" || !published) return null;
  const origin = /^https?:\/\//i.test(gateway) ? new URL(gateway).origin : "";
  return `${origin}/open/${segment(agreement.id)}`;
}

export function PublicAgreementLink({
  agreement,
  compact = false,
}: {
  agreement: Agreement;
  compact?: boolean;
}) {
  const href = agreementUrl(agreement);
  if (!href) return null;
  return (
    <Button asChild size={compact ? "icon_sm" : "sm"} variant={compact ? "ghost" : "outline"}>
      <a
        href={href}
        target="_blank"
        rel="noopener noreferrer"
        title="Open public ODRL agreement"
        aria-label={`Open public agreement ${agreement.id}`}
      >
        <ExternalLink aria-hidden="true" />
        {!compact && "Public agreement"}
      </a>
    </Button>
  );
}

// Published datasets and distributions are served by profile, under the authenticated gateway.
export function PublishedCatalogLink({
  id,
  profile = "dsp",
  label = "Published catalog",
}: {
  id: string;
  profile?: CatalogProfile;
  label?: string;
}) {
  if (!id) return null;
  const path = getGetCatalogInProfileUrl(segment(id), profile, { format: "jsonld" });
  const base = (getApiGatewayBase() || "/admin/api").replace(/\/$/, "");
  return (
    <Button asChild size="sm" variant="outline">
      <a
        href={base + path}
        target="_blank"
        rel="noopener noreferrer"
        title={`Open the full ${profile.toUpperCase()} catalog as JSON-LD using your admin session`}
      >
        <ExternalLink aria-hidden="true" /> {label}
      </a>
    </Button>
  );
}

export function ResourceLink({ href, label }: { href?: string; label: string }) {
  if (!href || !/^https?:\/\//i.test(href)) return null;
  return (
    <Button asChild size="sm" variant="outline">
      <a href={href} target="_blank" rel="noopener noreferrer">
        <ExternalLink aria-hidden="true" /> {label}
      </a>
    </Button>
  );
}
