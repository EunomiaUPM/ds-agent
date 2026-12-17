import React from "react";
import { PolicyVocabulary, usePolicyVocabulary } from "shared/src/data/policyVocabulary";
import { PolicyTermSelect } from "shared/src/components/policy/PolicyTermSelect";
import { Link } from "@tanstack/react-router";
import { ArrowRight, Check, CheckCircle2, Layers, Plug, Plus, Scale, Trash2 } from "lucide-react";
import { Badge, Button, cn, Input, SegmentedControl } from "@eunomia/ui";
import type { DatasetForm, DistributionForm } from "shared/src/data/dcat";
import { PolicyTemplateApi, type ParameterValues } from "shared/src/data/policyTemplateApi";
import { TemplateParameterFields } from "shared/src/components/policy/TemplateParameterFields";
import { ControlPointChips } from "shared/src/components/policy/ControlPointChips";
import type { PolicyTemplateDto } from "shared/src/data/orval/model";

// Pieces of the layered publish page: the layer frame, the terms editors, the preview and the result.

export type LayerId = 1 | 2 | 3 | 4;
export type TermsMode = "library" | "quick" | "none";
export type QuickPreset = "permissive" | "thirty-days" | "read-only" | "custom";

export interface ConstraintRow {
  id: string;
  leftOperand: string;
  operator: string;
  rightOperand: string;
}

export interface CreatedOffering {
  dataset?: { "@id"?: string };
  distribution?: { "@id"?: string };
  policy?: { id?: string };
}

export const ODRL = PolicyVocabulary.ODRL;
const QUICK: { value: QuickPreset; label: string; hint: string }[] = [
  { value: "permissive", label: "Use", hint: "odrl:use with no conditions" },
  { value: "thirty-days", label: "30 days", hint: "odrl:use for 30 days after the agreement" },
  { value: "read-only", label: "Read only", hint: "odrl:read" },
  { value: "custom", label: "Custom", hint: "Your own action and conditions" },
];

/** One layer: a node on the rail and a box that shows the form when open, a summary when done. */
export function PublishLayer({
  n,
  title,
  hint,
  Icon,
  open,
  done,
  onEdit,
  summary,
  children,
}: {
  n: number;
  title: string;
  hint: string;
  Icon: React.ComponentType<{ className?: string }>;
  open: boolean;
  done: boolean;
  onEdit: () => void;
  summary: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <li className="relative grid grid-cols-[2rem_minmax(0,1fr)] gap-4">
      <span
        className={cn(
          "relative z-10 mt-2 flex h-8 w-8 items-center justify-center rounded-full border-2 text-xs font-semibold",
          done
            ? "border-success-500 bg-success-500 text-white"
            : open
              ? "border-brand-sky bg-surface-0 text-brand-sky"
              : "border-line-strong bg-surface-0 text-muted-foreground",
        )}
      >
        {done && !open ? <Check className="h-4 w-4" /> : n}
      </span>
      <section
        className={cn(
          "rounded-lg border bg-surface-1 shadow-sm",
          open ? "border-line-strong" : "border-line",
        )}
      >
        <div className="flex min-h-12 items-center gap-2 px-4 py-2">
          <Icon className={cn("h-4 w-4", open ? "text-brand-sky" : "text-muted-foreground")} />
          <h2
            className={cn(
              "text-sm font-semibold",
              open || done ? "text-text" : "text-foreground-300",
            )}
          >
            {title}
          </h2>
          <span className="text-2xs text-muted-foreground">{hint}</span>
          <span className="flex-1" />
          {!open && (done || summary) && (
            <Button size="xs" variant="ghost" onClick={onEdit}>
              Edit
            </Button>
          )}
          {!open && !done && !summary && (
            <Button size="xs" variant="ghost" onClick={onEdit}>
              Open
            </Button>
          )}
        </div>
        {open ? (
          <div className="space-y-4 border-t border-line px-4 py-4">{children}</div>
        ) : (
          done && summary && <div className="border-t border-line px-4 py-3">{summary}</div>
        )}
      </section>
    </li>
  );
}

export function PublishNext({ onClick, label }: { onClick: () => void; label: string }) {
  return (
    <div className="flex justify-end">
      <Button onClick={onClick}>
        {label}
        <ArrowRight />
      </Button>
    </div>
  );
}

export function PublishDatasetSummary({ form }: { form: DatasetForm }) {
  return (
    <div className="space-y-2">
      <p className="text-xs text-text">{form.title}</p>
      {form.keywords.length > 0 && (
        <div className="flex flex-wrap gap-1">
          {form.keywords.map((k) => (
            <Badge key={k}>{k}</Badge>
          ))}
        </div>
      )}
    </div>
  );
}

/** Pick a whole policy of the library and fill in its parameters. */
export function PublishLibraryTerms({
  policies,
  selected,
  onSelect,
  template,
  values,
  onValues,
}: {
  policies: PolicyTemplateDto[];
  selected: string;
  onSelect: (reference: string) => void;
  template?: PolicyTemplateDto;
  values: ParameterValues;
  onValues: (values: ParameterValues) => void;
}) {
  if (policies.length === 0) {
    return (
      <p className="text-xs text-muted-foreground">
        Your library has no whole policies yet.{" "}
        <Link to="/my-catalog/policies/new" className="text-brand-sky hover:underline">
          Compose one
        </Link>{" "}
        or use the quick terms.
      </p>
    );
  }
  return (
    <div className="space-y-4">
      <div className="grid grid-cols-1 gap-2 md:grid-cols-2">
        {policies.map((t) => {
          const ref = PolicyTemplateApi.reference(t);
          const on = ref === selected;
          return (
            <button
              key={ref}
              type="button"
              onClick={() => onSelect(ref)}
              aria-pressed={on}
              className={cn(
                "flex flex-col gap-1.5 rounded-md border px-3 py-2.5 text-left transition-colors",
                on
                  ? "border-brand-sky bg-brand-sky/10"
                  : "border-line bg-surface-1 hover:border-line-strong",
              )}
            >
              <span className="flex items-center gap-2 text-xs font-semibold text-text">
                <Scale
                  className={cn("h-3.5 w-3.5", on ? "text-brand-sky" : "text-muted-foreground")}
                />
                {PolicyTemplateApi.title(t)}
                <span className="font-mono text-2xs font-normal text-muted-foreground">
                  v{t.version}
                </span>
              </span>
              {t.description && (
                <span className="text-2xs text-muted-foreground">
                  {PolicyTemplateApi.text(t.description)}
                </span>
              )}
              <ControlPointChips points={t.controlPoints} />
            </button>
          );
        })}
      </div>
      {template && Object.keys(template.parameters).length > 0 && (
        <div className="rounded-md border border-line bg-surface-2 p-3">
          <p className="mb-2 text-2xs font-semibold uppercase tracking-[0.08em] text-muted-foreground">
            Parameters
          </p>
          <TemplateParameterFields
            parameters={template.parameters}
            values={values}
            onChange={onValues}
          />
        </div>
      )}
    </div>
  );
}

/** An action and plain conditions written by hand, sent as the offering's policy. */
export function PublishQuickTerms({
  preset,
  onPreset,
  description,
  onDescription,
  action,
  onAction,
  constraints,
  onConstraints,
}: {
  preset: QuickPreset;
  onPreset: (preset: QuickPreset) => void;
  description: string;
  onDescription: (value: string) => void;
  action: string;
  onAction: (value: string) => void;
  constraints: ConstraintRow[];
  onConstraints: (rows: ConstraintRow[]) => void;
}) {
  const vocabulary = usePolicyVocabulary();
  const update = (id: string, field: keyof ConstraintRow, value: string) =>
    onConstraints(constraints.map((c) => (c.id === id ? { ...c, [field]: value } : c)));
  return (
    <div className="space-y-4">
      <SegmentedControl<QuickPreset>
        ariaLabel="Preset"
        value={preset}
        onChange={onPreset}
        options={QUICK}
      />
      <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
        <label className="space-y-1.5">
          <span className="text-xs text-foreground-300">Description</span>
          <Input value={description} onChange={(e) => onDescription(e.target.value)} />
        </label>
        <label className="space-y-1.5">
          <span className="text-xs text-foreground-300">Action</span>
          <PolicyTermSelect
            terms={vocabulary?.actionsFor("offer")}
            value={action}
            onChange={onAction}
            toValue={(t) => PolicyVocabulary.iri(t.key)}
            placeholder="Action"
            className="font-mono"
          />
        </label>
      </div>
      <div className="space-y-2">
        <div className="flex items-center justify-between">
          <span className="text-xs text-foreground-300">Conditions</span>
          <Button
            size="xs"
            variant="outline"
            onClick={() =>
              onConstraints([
                ...constraints,
                {
                  id: Math.random().toString(36).slice(2, 9),
                  leftOperand: "",
                  operator: `${ODRL}eq`,
                  rightOperand: "",
                },
              ])
            }
          >
            <Plus /> Add condition
          </Button>
        </div>
        {constraints.length === 0 && (
          <p className="text-2xs text-muted-foreground">
            No conditions: the action is always allowed.
          </p>
        )}
        {constraints.map((c) => (
          <div key={c.id} className="flex items-center gap-2">
            <PolicyTermSelect
              terms={vocabulary?.leftOperands}
              value={c.leftOperand}
              onChange={(v) => update(c.id, "leftOperand", v)}
              toValue={(t) => PolicyVocabulary.iri(t.key)}
              placeholder="Condition on…"
              ariaLabel="Left operand"
              className="flex-1 font-mono"
            />
            <PolicyTermSelect
              terms={vocabulary?.operatorsFor(c.leftOperand)}
              value={c.operator}
              onChange={(v) => update(c.id, "operator", v)}
              toValue={(t) => PolicyVocabulary.iri(t.key)}
              placeholder="Operator"
              ariaLabel="Operator"
              operator
              className="w-32 font-mono"
            />
            <Input
              value={c.rightOperand}
              placeholder={PolicyVocabulary.placeholder(
                vocabulary?.leftOperand(c.leftOperand)?.kind,
              )}
              onChange={(e) => update(c.id, "rightOperand", e.target.value)}
              aria-label="Right operand"
              className="flex-1 font-mono"
            />
            <Button
              size="icon_sm"
              variant="ghost"
              aria-label="Remove condition"
              onClick={() => onConstraints(constraints.filter((x) => x.id !== c.id))}
            >
              <Trash2 />
            </Button>
          </div>
        ))}
      </div>
    </div>
  );
}

/** The dataset as a card of the catalog, updated as the layers are filled in. */
export function PublishPreview({
  form,
  distribution,
  terms,
  draft,
}: {
  form: DatasetForm;
  distribution: DistributionForm;
  terms?: string;
  draft: boolean;
}) {
  return (
    <section className="rounded-xl bg-surface-well p-4">
      <p className="mb-3 text-2xs font-semibold uppercase tracking-[0.08em] text-muted-foreground">
        Catalog preview
      </p>
      <article className="space-y-3 rounded-lg border border-line bg-surface-1 p-4 shadow-sm">
        <div className="flex items-start gap-2">
          <span
            className={cn(
              "flex-1 text-sm font-semibold",
              form.title ? "text-text" : "text-muted-foreground",
            )}
          >
            {form.title || "Untitled dataset"}
          </span>
          <Badge variant={draft ? "warning" : "success"}>{draft ? "draft" : "published"}</Badge>
        </div>
        {form.description && (
          <p className="line-clamp-3 text-xs text-muted-foreground">{form.description}</p>
        )}
        {form.keywords.length > 0 && (
          <div className="flex flex-wrap gap-1">
            {form.keywords.map((k) => (
              <Badge key={k}>{k}</Badge>
            ))}
          </div>
        )}
        <div className="flex flex-wrap gap-2 border-t border-line pt-3">
          <Badge variant={terms ? "secondary" : "outline"}>
            <Scale className="h-3 w-3" /> {terms ?? "No policy"}
          </Badge>
          <Badge variant="info">
            <Layers className="h-3 w-3" /> {distribution.format || "distribution"}
          </Badge>
        </div>
      </article>
    </section>
  );
}

/** What was created, with the next step: binding a connector to the distribution. */
export function PublishCreated({
  created,
  title,
  onBind,
  onAnother,
}: {
  created: CreatedOffering;
  title: string;
  onBind: () => void;
  onAnother: () => void;
}) {
  const rows: [string, string | undefined][] = [
    ["Dataset", created.dataset?.["@id"]],
    ["Distribution", created.distribution?.["@id"]],
    ["Policy", created.policy?.id],
  ];
  return (
    <div className="max-w-3xl space-y-4">
      <section className="rounded-lg border border-line bg-surface-1 shadow-sm">
        <div className="flex items-center gap-2 border-b border-line px-4 py-3">
          <CheckCircle2 className="h-4 w-4 text-success-600 dark:text-success-400" />
          <h2 className="text-sm font-semibold text-text">{title}</h2>
        </div>
        <dl className="divide-y divide-line">
          {rows
            .filter(([, v]) => v)
            .map(([label, value]) => (
              <div key={label} className="grid grid-cols-[8rem_minmax(0,1fr)] gap-4 px-4 py-2.5">
                <dt className="text-2xs text-muted-foreground">{label}</dt>
                <dd className="break-all font-mono text-2xs text-text">{value}</dd>
              </div>
            ))}
        </dl>
      </section>
      <div className="flex flex-wrap items-center gap-2">
        <Button onClick={onBind}>
          <Plug /> Bind a connector
        </Button>
        <Link to="/my-catalog">
          <Button variant="outline">Go to my catalog</Button>
        </Link>
        <Button variant="ghost" onClick={onAnother}>
          Publish another
        </Button>
      </div>
    </div>
  );
}
