// The policies over a catalog or dataset, its own and those that come down from the catalogs
// above: the terms consumers agree to (offers and clauses) and who may reach them (governance).

import React, { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { Pencil, Plus, Trash2 } from "lucide-react";
import { Button, Identifier, QueryPanel, SegmentedControl } from "@eunomia/ui";
import { CatalogResources, answered } from "shared/src/data/catalogResources";
import { GovernanceDocument } from "shared/src/data/governanceDocument";
import { deleteCatalogClauses, putCatalogClauses } from "shared/src/data/orval/clauses/clauses";
import type {
  EffectiveOfferDto,
  OriginatedClauses,
  OriginatedGovernance,
  OriginatedOffer,
  ResourcePolicies,
} from "shared/src/data/orval/model";
import { useGetResourcePolicies } from "shared/src/data/orval/resource-policies/resource-policies";
import { PolicyTemplateApi } from "shared/src/data/policyTemplateApi";
import { usePolicyLibrary } from "shared/src/data/usePolicyLibrary";
import { PolicyTreeOps } from "shared/src/components/policy/builder/policyTree";
import { ClausesView } from "shared/src/components/policy/ClausesView";
import { OdrlRulesView } from "shared/src/components/policy/OdrlRulesView";
import { PolicyCard } from "shared/src/components/policy/PolicyCard";
import { PolicyComposer } from "shared/src/components/policy/PolicyComposer";
import { PolicyDetailDialog } from "shared/src/components/policy/PolicyDetailDialog";
import { GovernancePanel } from "./GovernancePanel";
import { PolicyOriginBadge } from "./PolicyOrigin";
import { usePolicyChange } from "./usePolicyChange";

type View = "contract" | "published" | "governance";

const VIEWS: { value: View; label: string; hint: string }[] = [
  { value: "contract", label: "Offers", hint: "The terms consumers agree to, as they are written" },
  { value: "published", label: "As published", hint: "What consumers find over DSP" },
  { value: "governance", label: "Governance", hint: "Who sees it and who may negotiate it" },
];

interface Props {
  kind: "catalog" | "dataset";
  resourceId: string;
  title?: string;
  /** What else a published offer of a dataset allows, such as sending it to a participant. */
  offerActions?: (offer: EffectiveOfferDto) => React.ReactNode;
}

export function ResourcePoliciesPanel({ kind, resourceId, title, offerActions }: Props) {
  const { data, isPending, refetch } = useGetResourcePolicies(resourceId);
  const [view, setView] = useState<View>("contract");
  const { change, dialog } = usePolicyChange(resourceId);
  const policies = data?.status === 200 ? data.data : undefined;

  return (
    <QueryPanel pending={isPending} failed={!policies} retry={refetch}>
      {policies && (
        <div className="space-y-5">
          <div className="flex flex-wrap items-center gap-3">
            <SegmentedControl
              value={view}
              onChange={setView}
              options={VIEWS.filter((v) => v.value !== "published" || kind === "dataset")}
              ariaLabel="Policies"
            />
            <span className="text-sm text-foreground-300">
              {VIEWS.find((v) => v.value === view)?.hint}
            </span>
          </div>
          {view === "contract" && (
            <ContractView
              kind={kind}
              resourceId={resourceId}
              title={title}
              policies={policies}
              change={change}
              offerActions={offerActions}
            />
          )}
          {view === "published" && (
            <PublishedView offers={policies.effective ?? []} offerActions={offerActions} />
          )}
          {view === "governance" && (
            <>
              <InheritedGovernance
                policies={(policies.governance ?? []).filter((g) => g.origin.inherited)}
              />
              {policies.governance ? (
                <GovernancePanel resourceId={resourceId} noun={kind} change={change} />
              ) : (
                <Nothing>Only who may change this {kind} sees its governance.</Nothing>
              )}
            </>
          )}
        </div>
      )}
      {dialog}
    </QueryPanel>
  );
}

function Nothing({ children }: { children: React.ReactNode }) {
  return (
    <p className="rounded-lg border border-dashed border-line px-4 py-6 text-center text-sm text-foreground-300">
      {children}
    </p>
  );
}

function Heading({ children, action }: { children: React.ReactNode; action?: React.ReactNode }) {
  return (
    <div className="flex min-h-8 items-center justify-between gap-3">
      <h3 className="text-sm font-semibold">{children}</h3>
      {action}
    </div>
  );
}

interface ContractProps extends Props {
  policies: ResourcePolicies;
  change: ReturnType<typeof usePolicyChange>["change"];
}

/** The offers and clauses as they are written, each where it was written. */
function ContractView({ kind, resourceId, title, policies, change, offerActions }: ContractProps) {
  const queryClient = useQueryClient();
  const [composing, setComposing] = useState<"offer" | "clauses" | null>(null);
  const catalog = kind === "catalog";
  const ownClauses = policies.clauses.find((c) => !c.origin.inherited);
  const inheritedClauses = policies.clauses.filter((c) => c.origin.inherited);

  const addOffer = async (
    parts: Parameters<typeof PolicyTemplateApi.previewParts>[0],
    description?: string,
  ) =>
    change({
      title: "Add this offer to the catalog?",
      description: "Every dataset below publishes it as one more offer of its own.",
      confirmLabel: "Add offer",
      run: async () => {
        await PolicyTemplateApi.compose({
          entityId: resourceId,
          entityType: catalog ? "Catalog" : "Dataset",
          parts,
          description,
        });
        toast.success("Offer added.");
        await CatalogResources.invalidate(queryClient);
      },
    });

  const removeOffer = (offer: OriginatedOffer) =>
    change({
      title: "Delete this offer?",
      description: (
        <>
          <span className="font-medium text-text">
            {offer.policy.description || offer.policy.id}
          </span>{" "}
          is deleted for good, and consumers can no longer negotiate under it. Agreements already
          signed stay.
        </>
      ),
      confirmLabel: "Delete offer",
      destructive: true,
      always: true,
      run: async () => {
        await CatalogResources.removePolicy(offer.policy.id);
        toast.success("Deleted the offer.");
        await CatalogResources.invalidate(queryClient);
      },
    });

  const saveClauses = (odrl: unknown) =>
    change({
      title: "Change the clauses of this catalog?",
      description: "Every offer below carries them from now on. Agreements already signed stay.",
      confirmLabel: "Save clauses",
      run: async () => {
        CatalogResources.check(
          await answered(putCatalogClauses(resourceId, PolicyTreeOps.clausesOf(odrl))),
          "save the clauses",
        );
        toast.success("Clauses saved.");
        await CatalogResources.invalidate(queryClient);
      },
    });

  const removeClauses = () =>
    change({
      title: "Remove the clauses of this catalog?",
      description: "The offers below no longer carry them. Agreements already signed stay.",
      confirmLabel: "Remove clauses",
      destructive: true,
      always: true,
      run: async () => {
        CatalogResources.check(
          await answered(deleteCatalogClauses(resourceId)),
          "remove the clauses",
        );
        toast.success("Clauses removed.");
        await CatalogResources.invalidate(queryClient);
      },
    });

  return (
    <>
      <section className="space-y-3">
        <Heading
          action={
            <Button size="sm" onClick={() => setComposing("offer")}>
              <Plus /> Add offer
            </Button>
          }
        >
          Offers
        </Heading>
        {policies.offers.length === 0 ? (
          <Nothing>
            {catalog
              ? "No offers here. One added here is published by every dataset below."
              : "No offer reaches this dataset yet, so consumers cannot negotiate it."}
          </Nothing>
        ) : (
          <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
            {policies.offers.map((offer) => {
              const published = policies.effective?.find((e) => e.source === offer.policy.id);
              return (
                <PolicyCard
                  key={offer.policy.id}
                  policy={offer.policy}
                  badge={<PolicyOriginBadge origin={offer.origin} />}
                  actions={
                    <>
                      <PolicyDetailDialog policy={offer.policy} />
                      {!offer.origin.inherited && (
                        <Button size="sm" variant="ghost" onClick={() => removeOffer(offer)}>
                          <Trash2 /> Delete
                        </Button>
                      )}
                      {published && offerActions?.(published)}
                    </>
                  }
                />
              );
            })}
          </div>
        )}
      </section>

      <section className="space-y-3">
        <Heading
          action={
            catalog &&
            !ownClauses && (
              <Button size="sm" variant="outline" onClick={() => setComposing("clauses")}>
                <Plus /> Add clauses
              </Button>
            )
          }
        >
          Clauses
        </Heading>
        <p className="text-sm text-foreground-300">
          {catalog
            ? "Conditions, prohibitions and commitments that every offer below carries, besides its own."
            : "Conditions, prohibitions and commitments the catalogs above add to every offer here."}
        </p>
        {policies.clauses.length === 0 && <Nothing>No clauses.</Nothing>}
        {ownClauses && (
          <ClausesCard
            clauses={ownClauses}
            actions={
              <>
                <Button size="sm" variant="ghost" onClick={() => setComposing("clauses")}>
                  <Pencil /> Edit
                </Button>
                <Button size="sm" variant="ghost" onClick={removeClauses}>
                  <Trash2 /> Remove
                </Button>
              </>
            }
          />
        )}
        {inheritedClauses.map((clauses) => (
          <ClausesCard key={clauses.origin.id} clauses={clauses} />
        ))}
      </section>

      <PolicyComposer
        open={composing === "offer"}
        onOpenChange={(open) => !open && setComposing(null)}
        targetLabel={title || resourceId}
        onSubmit={(parts, description) => addOffer(parts, description)}
      />
      <PolicyComposer
        mode="clauses"
        open={composing === "clauses"}
        onOpenChange={(open) => !open && setComposing(null)}
        targetLabel={title || resourceId}
        clauses={ownClauses?.policy.content}
        onSubmit={(_parts, _description, odrl) => saveClauses(odrl)}
      />
    </>
  );
}

function ClausesCard({
  clauses: { origin, policy },
  actions,
}: {
  clauses: OriginatedClauses;
  actions?: React.ReactNode;
}) {
  return (
    <article className="space-y-3 rounded-xl border border-line bg-surface-2 p-4">
      <div className="flex min-h-8 items-center justify-between gap-3">
        <PolicyOriginBadge origin={origin} />
        {actions && <span className="flex gap-1">{actions}</span>}
      </div>
      <ClausesView clauses={policy.content} />
    </article>
  );
}

/** A dataset's offers exactly as DSP publishes them: own and inherited, clauses applied. */
function PublishedView({
  offers,
  offerActions,
}: {
  offers: EffectiveOfferDto[];
  offerActions?: Props["offerActions"];
}) {
  if (offers.length === 0) {
    return <Nothing>No offer is published, so consumers cannot negotiate this dataset.</Nothing>;
  }
  return (
    <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
      {offers.map((offer) => (
        <PolicyCard
          key={offer.id}
          policy={offer}
          badge={
            <span className="flex flex-wrap items-center gap-x-2 text-xs font-normal text-muted-foreground">
              {offer.source !== offer.id && (
                <span className="inline-flex items-center gap-1">
                  comes from offer <Identifier value={offer.source} />
                </span>
              )}
              {offer.clausesFrom.length > 0 && (
                <span>
                  with the clauses of {offer.clausesFrom.length}{" "}
                  {offer.clausesFrom.length === 1 ? "catalog" : "catalogs"}
                </span>
              )}
            </span>
          }
          actions={
            <>
              <PolicyDetailDialog policy={offer} />
              {offerActions?.(offer)}
            </>
          }
        />
      ))}
    </div>
  );
}

/** The governance of the catalogs above: a participant needs all of them. */
function InheritedGovernance({ policies }: { policies: OriginatedGovernance[] }) {
  const { templates } = usePolicyLibrary();
  if (policies.length === 0) return null;
  return (
    <section className="space-y-3">
      <Heading>From the catalogs above</Heading>
      {policies.map(({ origin, policy }) => {
        const read = GovernanceDocument.read(policy.content, templates);
        return (
          <article
            key={origin.id}
            className="space-y-2 rounded-xl border border-line bg-surface-2 p-4 text-sm"
          >
            <PolicyOriginBadge origin={origin} />
            {read ? (
              <p>{GovernanceDocument.summary(read)}</p>
            ) : (
              <OdrlRulesView policy={policy.content} />
            )}
          </article>
        );
      })}
    </section>
  );
}
