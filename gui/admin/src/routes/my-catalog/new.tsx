import { useMemo, useState } from "react";
import { PolicyVocabulary } from "shared/src/data/policyVocabulary";
import { createFileRoute, Link } from "@tanstack/react-router";
import { toast } from "sonner";
import {
  Check,
  CheckCircle2,
  Circle,
  Code2,
  Database,
  Eye,
  Layers,
  Loader2,
  Plug,
  Scale,
} from "lucide-react";

import { Badge, Button, cn, PageHeader, PageLayout, SegmentedControl } from "@eunomia/ui";

import {
  useCreateDatasetOffering,
  useGetMainCatalogs,
} from "shared/src/data/orval/catalogs/catalogs";
import { useGetDataServicesByCatalogId } from "shared/src/data/orval/data-services/data-services";
import { useGetAllPolicyTemplates } from "shared/src/data/orval/policy-templates/policy-templates";
import { CatalogViews, type CatalogDoc } from "shared/src/data/catalog";
import {
  DcatForms,
  DcatVocabularies,
  type DatasetForm,
  type DistributionForm,
  type FormProblems,
} from "shared/src/data/dcat";
import { PolicyTemplateApi, type ParameterValues } from "shared/src/data/policyTemplateApi";
import { DatasetFields, DistributionFields } from "shared/src/components/catalog/DcatFields";
import { InstantiateConnectorDialog } from "shared/src/components/connector/InstantiateConnectorDialog";
import type {
  DatasetDocument,
  DistributionDocument,
  NewDatasetOfferingDto,
  OdrlAtomicConstraintOperator,
  PaginatedPolicyTemplateDto,
} from "shared/src/data/orval/model";

import {
  PublishCreated,
  PublishDatasetSummary,
  PublishLayer,
  PublishLibraryTerms,
  PublishNext,
  PublishPreview,
  PublishQuickTerms,
  ODRL,
  type ConstraintRow,
  type CreatedOffering,
  type LayerId,
  type QuickPreset,
  type TermsMode,
} from "../../components/publish/PublishLayers";

export const Route = createFileRoute("/my-catalog/new")({
  component: PublishPage,
});

/** Publishes a dataset offering in four layers that fold into summaries as they are done. */
function PublishPage() {
  const [open, setOpen] = useState<LayerId>(1);
  const [done, setDone] = useState<Set<LayerId>>(new Set());

  const { data: mainCatalogData } = useGetMainCatalogs();
  const catalogId =
    mainCatalogData?.status === 200
      ? CatalogViews.catalog(mainCatalogData.data as CatalogDoc).id
      : "";
  const { data: dataServicesData } = useGetDataServicesByCatalogId(catalogId, {
    query: { enabled: !!catalogId },
  });
  const dataServices =
    dataServicesData?.status === 200
      ? CatalogViews.list(dataServicesData.data, CatalogViews.dataService)
      : [];

  const [datasetForm, setDatasetForm] = useState<DatasetForm>(DcatForms.emptyDataset);
  const [distributionForm, setDistributionForm] = useState<DistributionForm>(
    DcatForms.emptyDistribution,
  );
  const [datasetProblems, setDatasetProblems] = useState<FormProblems>({});
  const [distributionProblems, setDistributionProblems] = useState<FormProblems>({});

  const [termsMode, setTermsMode] = useState<TermsMode>("library");
  const [templateRef, setTemplateRef] = useState("");
  const [templateValues, setTemplateValues] = useState<ParameterValues>({});
  const [quickPreset, setQuickPreset] = useState<QuickPreset>("permissive");
  const [policyDescription, setPolicyDescription] = useState("Use of the dataset");
  const [policyAction, setPolicyAction] = useState(`${ODRL}use`);
  const [constraints, setConstraints] = useState<ConstraintRow[]>([]);

  const [asDraft, setAsDraft] = useState(false);
  const [created, setCreated] = useState<CreatedOffering | null>(null);
  const [binding, setBinding] = useState(false);

  const { data: libraryData } = useGetAllPolicyTemplates({ limit: 100 });
  const policies = useMemo(() => {
    const items =
      libraryData?.status === 200 ? (libraryData.data as PaginatedPolicyTemplateDto).items : [];
    return PolicyTemplateApi.group(items)
      .map((g) => g.latest)
      .filter((t) => (t.kind ?? "policy") === "policy");
  }, [libraryData]);
  const template = policies.find((t) => PolicyTemplateApi.reference(t) === templateRef);
  const missingValues = template
    ? PolicyTemplateApi.missing(template.parameters, templateValues)
    : [];

  // Keeps the distribution title following the dataset's until the user changes it.
  const changeDataset = (next: DatasetForm) => {
    const following =
      !distributionForm.title || distributionForm.title === `${datasetForm.title} Distribution`;
    setDatasetForm(next);
    if (following && next.title !== datasetForm.title) {
      setDistributionForm({
        ...distributionForm,
        title: next.title ? `${next.title} Distribution` : "",
      });
    }
  };

  const pickTemplate = (reference: string) => {
    setTemplateRef(reference);
    const t = policies.find((x) => PolicyTemplateApi.reference(x) === reference);
    setTemplateValues(t ? PolicyTemplateApi.defaults(t.parameters) : {});
  };

  const applyQuick = (preset: QuickPreset) => {
    setQuickPreset(preset);
    if (preset === "permissive") {
      setPolicyAction(`${ODRL}use`);
      setPolicyDescription("Use of the dataset");
      setConstraints([]);
    } else if (preset === "thirty-days") {
      setPolicyAction(`${ODRL}use`);
      setPolicyDescription("Use for 30 days after the agreement");
      setConstraints([
        {
          id: "c1",
          leftOperand: PolicyVocabulary.iri("eunomia:sinceAgreement"),
          operator: `${ODRL}lteq`,
          rightOperand: "P30D",
        },
      ]);
    } else if (preset === "read-only") {
      setPolicyAction(`${ODRL}read`);
      setPolicyDescription("Read the dataset");
      setConstraints([]);
    }
  };

  /** Validates a layer, marks it done and opens the next one. */
  const finish = (layer: LayerId) => {
    if (layer === 1) {
      const problems = DcatForms.datasetProblems(datasetForm);
      setDatasetProblems(problems);
      if (Object.keys(problems).length > 0) return;
    }
    if (layer === 2) {
      const problems = DcatForms.distributionProblems(distributionForm);
      setDistributionProblems(problems);
      if (Object.keys(problems).length > 0) return;
    }
    if (layer === 3 && termsMode === "library") {
      if (!template)
        return toast.error("Pick a policy from the library, or choose another option.");
      if (missingValues.length > 0) return toast.error(`Fill in ${missingValues.join(", ")}.`);
    }
    setDone((d) => new Set(d).add(layer));
    setOpen(Math.min(layer + 1, 4) as LayerId);
  };

  const payload: NewDatasetOfferingDto = useMemo(() => {
    const offering: NewDatasetOfferingDto = {
      dataset: DcatForms.datasetDocument(datasetForm, {
        inCatalog: catalogId || undefined,
        publicationState: asDraft ? "draft" : undefined,
      }) as DatasetDocument,
      distribution: DcatForms.distributionDocument(distributionForm) as DistributionDocument,
    };
    if (termsMode === "quick") {
      offering.policy = {
        description: policyDescription.trim() || undefined,
        action: policyAction.trim() || undefined,
        profile: ODRL,
        constraints:
          constraints.length > 0
            ? constraints.map((c) => ({
                leftOperand: c.leftOperand,
                operator: c.operator as OdrlAtomicConstraintOperator,
                rightOperand: c.rightOperand,
              }))
            : undefined,
      };
    }
    return offering;
  }, [
    datasetForm,
    asDraft,
    catalogId,
    distributionForm,
    termsMode,
    policyDescription,
    policyAction,
    constraints,
  ]);

  const createOffering = useCreateDatasetOffering();
  const publish = async () => {
    const problems = DcatForms.datasetProblems(datasetForm);
    if (Object.keys(problems).length > 0) {
      setDatasetProblems(problems);
      setOpen(1);
      return toast.error("The dataset needs a look before publishing.");
    }
    try {
      const res = await createOffering.mutateAsync({ data: payload });
      if (res.status !== 201) {
        return toast.error("The offering was not created.");
      }
      const result = res.data as CreatedOffering;
      const datasetId = result.dataset?.["@id"];
      // A library policy becomes the dataset's offer once the dataset exists.
      if (termsMode === "library" && template && datasetId) {
        try {
          await PolicyTemplateApi.compose({
            entityId: datasetId,
            entityType: "Dataset",
            parts: [
              {
                "@ref": PolicyTemplateApi.reference(template),
                with: PolicyTemplateApi.given(templateValues),
              },
            ],
            description: PolicyTemplateApi.title(template),
          });
        } catch (e) {
          toast.error(`Dataset published, but the policy could not be attached: ${String(e)}`);
        }
      }
      toast.success(asDraft ? "Draft saved" : "Dataset published");
      setCreated(result);
    } catch (e) {
      toast.error(`Could not publish: ${e instanceof Error ? e.message : String(e)}`);
    }
  };

  const reset = () => {
    setCreated(null);
    setDatasetForm(DcatForms.emptyDataset());
    setDistributionForm(DcatForms.emptyDistribution());
    setDone(new Set());
    setOpen(1);
  };

  const termsSummary =
    termsMode === "none"
      ? "No policy"
      : termsMode === "library"
        ? template
          ? PolicyTemplateApi.title(template)
          : "Not chosen"
        : policyDescription || "Custom ODRL";
  const checks: { label: string; ok: boolean }[] = [
    { label: "Dataset described", ok: done.has(1) },
    { label: "Delivery set", ok: done.has(2) },
    {
      label: termsMode === "none" ? "Published without a policy" : "Terms chosen",
      ok: done.has(3),
    },
  ];

  if (created) {
    return (
      <PageLayout>
        <PageHeader eyebrow="My catalog" title={asDraft ? "Draft saved" : "Dataset published"} />
        <PublishCreated
          created={created}
          title={datasetForm.title}
          onBind={() => setBinding(true)}
          onAnother={reset}
        />
        <InstantiateConnectorDialog
          open={binding}
          onOpenChange={setBinding}
          distributionId={created.distribution?.["@id"]}
          distributionTitle={distributionForm.title}
        />
      </PageLayout>
    );
  }

  return (
    <PageLayout>
      <PageHeader
        eyebrow={
          <Link to="/my-catalog" className="hover:underline">
            My catalog
          </Link>
        }
        title="Publish dataset"
        description="Four layers, in order. Each one folds into a summary once it is done."
        actions={
          <Link to="/my-catalog">
            <Button variant="outline">Cancel</Button>
          </Link>
        }
      />

      <div className="grid grid-cols-1 gap-6 xl:grid-cols-[minmax(0,1fr)_22rem]">
        <ol className="relative space-y-4">
          <span className="absolute bottom-6 left-[15px] top-6 w-px bg-line-strong" aria-hidden />

          <PublishLayer
            n={1}
            title="Dataset"
            hint="What you publish"
            Icon={Database}
            open={open === 1}
            done={done.has(1)}
            onEdit={() => setOpen(1)}
            summary={<PublishDatasetSummary form={datasetForm} />}
          >
            <DatasetFields
              value={datasetForm}
              onChange={changeDataset}
              problems={datasetProblems}
            />
            <PublishNext onClick={() => finish(1)} label="Continue to delivery" />
          </PublishLayer>

          <PublishLayer
            n={2}
            title="Delivery"
            hint="How consumers get the data"
            Icon={Layers}
            open={open === 2}
            done={done.has(2)}
            onEdit={() => setOpen(2)}
            summary={
              <span className="flex flex-wrap items-center gap-2 text-xs text-text">
                {distributionForm.title}
                {distributionForm.format && <Badge variant="info">{distributionForm.format}</Badge>}
                {distributionForm.mediaType && (
                  <Badge variant="outline">
                    {DcatVocabularies.label(
                      DcatVocabularies.mediaTypes,
                      distributionForm.mediaType,
                    )}
                  </Badge>
                )}
              </span>
            }
          >
            <DistributionFields
              value={distributionForm}
              onChange={setDistributionForm}
              problems={distributionProblems}
              dataServices={dataServices}
              inheritedSchema={datasetForm.schema}
            />
            <p className="flex items-center gap-2 text-2xs text-muted-foreground">
              <Plug className="h-3.5 w-3.5" /> You bind a connector to the distribution once it is
              published.
            </p>
            <PublishNext onClick={() => finish(2)} label="Continue to terms" />
          </PublishLayer>

          <PublishLayer
            n={3}
            title="Terms"
            hint="Under which conditions"
            Icon={Scale}
            open={open === 3}
            done={done.has(3)}
            onEdit={() => setOpen(3)}
            summary={<span className="text-xs text-text">{termsSummary}</span>}
          >
            <SegmentedControl<TermsMode>
              ariaLabel="Terms"
              value={termsMode}
              onChange={setTermsMode}
              options={[
                { value: "library", label: "From the library", hint: "A policy of your library" },
                { value: "quick", label: "Quick", hint: "An action and a few conditions" },
                { value: "none", label: "No policy", hint: "Attach one later" },
              ]}
            />
            {termsMode === "library" && (
              <PublishLibraryTerms
                policies={policies}
                selected={templateRef}
                onSelect={pickTemplate}
                template={template}
                values={templateValues}
                onValues={setTemplateValues}
              />
            )}
            {termsMode === "quick" && (
              <PublishQuickTerms
                preset={quickPreset}
                onPreset={applyQuick}
                description={policyDescription}
                onDescription={setPolicyDescription}
                action={policyAction}
                onAction={setPolicyAction}
                constraints={constraints}
                onConstraints={setConstraints}
              />
            )}
            {termsMode === "none" && (
              <p className="text-xs text-muted-foreground">
                Peers will see the dataset but cannot negotiate it until you attach a policy.
              </p>
            )}
            <PublishNext onClick={() => finish(3)} label="Continue to review" />
          </PublishLayer>

          <PublishLayer
            n={4}
            title="Review and publish"
            hint="What peers will see"
            Icon={Eye}
            open={open === 4}
            done={false}
            onEdit={() => setOpen(4)}
            summary={null}
          >
            <SegmentedControl<"published" | "draft">
              value={asDraft ? "draft" : "published"}
              onChange={(v) => setAsDraft(v === "draft")}
              ariaLabel="Publication"
              options={[
                { value: "published", label: "Publish now", hint: "Peers see it in DSP and DCAT" },
                { value: "draft", label: "Save as draft", hint: "Only here until you publish it" },
              ]}
            />
            <details className="rounded-md border border-line bg-surface-2 px-3 py-2 text-xs">
              <summary className="flex cursor-pointer items-center gap-2 text-foreground-300 hover:text-text">
                <Code2 className="h-3.5 w-3.5" /> Offering payload
              </summary>
              <pre className="mt-2 overflow-x-auto font-mono text-2xs text-foreground-300">
                {JSON.stringify(payload, null, 2)}
              </pre>
            </details>
            <div className="flex items-center gap-3">
              <Button onClick={publish} disabled={createOffering.isPending}>
                {createOffering.isPending ? <Loader2 className="animate-spin" /> : <Check />}
                {asDraft ? "Save draft" : "Publish"}
              </Button>
              {!checks.every((c) => c.ok) && (
                <span className="text-2xs text-muted-foreground">
                  Some layers are not confirmed yet; the dataset is checked again on publish.
                </span>
              )}
            </div>
          </PublishLayer>
        </ol>

        <aside className="space-y-4 xl:sticky xl:top-28 xl:self-start">
          <PublishPreview
            form={datasetForm}
            distribution={distributionForm}
            terms={termsMode === "none" ? undefined : termsSummary}
            draft={asDraft}
          />
          <section className="rounded-lg border border-line bg-surface-1 shadow-sm">
            <h2 className="flex h-10 items-center border-b border-line px-4 text-xs font-semibold text-text">
              Before publishing
            </h2>
            <ul className="space-y-1 px-4 py-3">
              {checks.map((c) => (
                <li
                  key={c.label}
                  className={cn(
                    "flex h-7 items-center gap-2 text-xs",
                    c.ok ? "text-text" : "text-muted-foreground",
                  )}
                >
                  {c.ok ? (
                    <CheckCircle2 className="h-4 w-4 text-success-600 dark:text-success-400" />
                  ) : (
                    <Circle className="h-4 w-4" />
                  )}
                  {c.label}
                </li>
              ))}
            </ul>
          </section>
        </aside>
      </div>
    </PageLayout>
  );
}
