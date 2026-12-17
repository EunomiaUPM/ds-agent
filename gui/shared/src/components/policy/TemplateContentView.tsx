import React from "react";
import { Ban, CheckCircle2, ClipboardList, GitMerge, Layers, Puzzle } from "lucide-react";
import { Badge, cn, formatOperator } from "@eunomia/ui";
import type { PolicyTemplateKind } from "shared/src/data/orval/model";
import { PolicyVocabulary, usePolicyVocabulary } from "shared/src/data/policyVocabulary";
import { OdrlRulesView } from "./OdrlRulesView";

type Json = Record<string, unknown>;

const LISTS = [
  {
    key: "permission",
    label: "Permission",
    Icon: CheckCircle2,
    tone: "text-success-600 dark:text-success-400",
  },
  {
    key: "prohibition",
    label: "Prohibition",
    Icon: Ban,
    tone: "text-danger-600 dark:text-danger-400",
  },
  {
    key: "obligation",
    label: "Obligation",
    Icon: ClipboardList,
    tone: "text-warn-600 dark:text-warn-400",
  },
] as const;

const LOGICAL: Record<string, string> = {
  and: "All of",
  andSequence: "All of, in order",
  or: "Any of",
  xone: "Exactly one of",
};

export interface TemplateContentViewProps {
  kind: PolicyTemplateKind;
  content: unknown;
  /** How a reference `id@version` is shown; a link on pages that have one. */
  renderRef?: (reference: string) => React.ReactNode;
  className?: string;
  vocabulary?: PolicyVocabulary;
}

/** A template's content read as structure: included policies, rules, OVC claims and commitments. */
export function TemplateContentView({
  kind,
  content,
  renderRef,
  className,
  vocabulary: givenVocabulary,
}: TemplateContentViewProps) {
  const loaded = usePolicyVocabulary();
  const vocabulary = givenVocabulary ?? loaded;
  const ref = renderRef ?? ((r: string) => <span className="font-mono">{r}</span>);
  const c = (content ?? {}) as Json;
  return (
    <div className={cn("space-y-3 text-sm", className)}>
      {kind === "constraint" && (
        <TemplateContentView.Constraint value={c} renderRef={ref} vocabulary={vocabulary} />
      )}
      {kind === "rule" &&
        LISTS.filter((l) => l.key in c).map((l) => (
          <TemplateContentView.Rule
            key={l.key}
            list={l}
            rule={c[l.key] as Json}
            renderRef={ref}
            vocabulary={vocabulary}
          />
        ))}
      {kind === "policy" && (
        <>
          {Array.isArray(c["@include"]) && (c["@include"] as Json[]).length > 0 && (
            <div className="rounded-lg border border-line p-3">
              <p className="mb-2 flex items-center gap-1.5 text-xs font-medium uppercase tracking-wide text-muted-foreground">
                <Layers className="h-3.5 w-3.5" /> Includes the rules of
              </p>
              <div className="flex flex-wrap gap-2">
                {(c["@include"] as Json[]).map((r, i) => (
                  <TemplateContentView.Ref key={i} value={r} renderRef={ref} />
                ))}
              </div>
            </div>
          )}
          {LISTS.flatMap((l) =>
            ((c[l.key] ?? []) as Json[]).map((rule, i) => (
              <TemplateContentView.Rule
                key={`${l.key}-${i}`}
                list={l}
                rule={rule}
                renderRef={ref}
                vocabulary={vocabulary}
              />
            )),
          )}
        </>
      )}
    </div>
  );
}

type RenderRef = (reference: string) => React.ReactNode;

/** A `$parameter` stands out; known vocabulary terms use their label. */
TemplateContentView.Value = function Value({
  value,
  vocabulary,
}: {
  value: unknown;
  vocabulary?: PolicyVocabulary;
}) {
  if (typeof value === "string" && /^\$[A-Za-z]/.test(value))
    return (
      <span className="rounded bg-brand-sky/10 px-1 font-mono text-2xs text-brand-sky">
        {value}
      </span>
    );
  const text =
    value == null
      ? ""
      : Array.isArray(value)
        ? OdrlRulesView.label(value, vocabulary)
        : typeof value === "string"
          ? vocabulary
            ? vocabulary.labelOf(value)
            : PolicyVocabulary.short(value)
          : JSON.stringify(value);
  return <span className="font-mono text-2xs text-text">{text}</span>;
};

/** A reference to another template, with the values it binds. */
TemplateContentView.Ref = function Ref({
  value,
  renderRef,
}: {
  value: Json;
  renderRef: RenderRef;
}) {
  const bindings = Object.entries((value.with ?? {}) as Json);
  return (
    <span className="inline-flex flex-wrap items-center gap-1.5 rounded-md border border-brand-sky/25 bg-brand-sky/[0.05] px-2 py-1">
      <Puzzle className="h-3.5 w-3.5 text-brand-sky" />
      <span className="text-xs">{renderRef(String(value["@ref"]))}</span>
      {bindings.map(([k, v]) => (
        <span key={k} className="inline-flex items-center gap-1 text-xs text-foreground-300">
          <span className="font-mono">{k.replace(/^\$/, "")}</span>=
          <TemplateContentView.Value value={v} />
        </span>
      ))}
    </span>
  );
};

TemplateContentView.Constraint = function Constraint({
  value,
  renderRef,
  vocabulary,
}: {
  value: Json;
  renderRef: RenderRef;
  vocabulary?: PolicyVocabulary;
}) {
  if ("@ref" in value) return <TemplateContentView.Ref value={value} renderRef={renderRef} />;
  const op = Object.keys(LOGICAL).find((k) => Array.isArray(value[k]));
  if (op)
    return (
      <div className="space-y-1.5">
        <span className="flex items-center gap-1.5 text-xs font-medium text-foreground-300">
          <GitMerge className="h-3.5 w-3.5" /> {LOGICAL[op]}
        </span>
        <div className="space-y-1.5 border-l-2 border-line pl-3">
          {(value[op] as Json[]).map((c, i) => (
            <TemplateContentView.Constraint
              key={i}
              value={c}
              renderRef={renderRef}
              vocabulary={vocabulary}
            />
          ))}
        </div>
      </div>
    );

  let ovcLeft: unknown;
  let ovcSubject: unknown;
  let operator: unknown;
  let rightOperand: unknown;
  for (const [k, v] of Object.entries(value)) {
    const key = PolicyVocabulary.key(k);
    if (key === "ovc:leftOperand") ovcLeft = v;
    else if (key === "ovc:credentialSubjectType") ovcSubject = v;
    else if (key === "odrl:operator") operator = v;
    else if (key === "odrl:rightOperand") rightOperand = v;
  }
  const leftRaw = value.leftOperand ?? ovcLeft;
  const left =
    ovcSubject !== undefined && typeof leftRaw === "string" && leftRaw.startsWith("$$")
      ? leftRaw.slice(1)
      : leftRaw;
  const opRaw = operator ?? value.operator;
  const right = rightOperand ?? value.rightOperand;
  const opText =
    typeof opRaw === "string" && !opRaw.startsWith("$")
      ? PolicyVocabulary.value(PolicyVocabulary.key(opRaw))
      : undefined;
  const declarative =
    ovcSubject === undefined &&
    typeof left === "string" &&
    Boolean(vocabulary?.isDeclarative(left));

  return (
    <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
      {ovcSubject !== undefined && (
        <span className="inline-flex items-center gap-1.5 text-xs text-muted-foreground">
          <Badge variant="outline" size="xs">
            Claim
          </Badge>
          <TemplateContentView.Value value={ovcSubject} />
        </span>
      )}
      <TemplateContentView.Value value={left} vocabulary={ovcSubject ? undefined : vocabulary} />
      <span className="text-xs text-muted-foreground">
        {opText ? formatOperator(opText) : <TemplateContentView.Value value={opRaw} />}
      </span>
      <TemplateContentView.Value value={right} vocabulary={vocabulary} />
      {declarative && (
        <Badge variant="outline" size="xs">
          Not checked
        </Badge>
      )}
    </div>
  );
};

TemplateContentView.Rule = function Rule({
  list,
  rule,
  renderRef,
  vocabulary,
}: {
  list: (typeof LISTS)[number];
  rule: Json;
  renderRef: RenderRef;
  vocabulary?: PolicyVocabulary;
}) {
  const std = OdrlRulesView.list<Json>(rule.constraint);
  const ovc: Json[] = [];
  for (const [k, v] of Object.entries(rule)) {
    if (PolicyVocabulary.key(k) === "ovc:constraint") ovc.push(...OdrlRulesView.list<Json>(v));
  }
  if (rule.assignee && typeof rule.assignee === "object" && !Array.isArray(rule.assignee)) {
    for (const [k, v] of Object.entries(rule.assignee as Json)) {
      if (PolicyVocabulary.key(k) === "ovc:refinement") ovc.push(...OdrlRulesView.list<Json>(v));
    }
  }
  const constraints = [...std, ...ovc];
  const rawAction = String(rule.action ?? "");
  const notChecked = !("@ref" in rule) && OdrlRulesView.isNotChecked(list.key, rule, vocabulary);

  return (
    <div className="rounded-lg border border-line p-3">
      <div className="flex flex-wrap items-center gap-2">
        <list.Icon className={cn("h-4 w-4", list.tone)} />
        <span className="font-medium">{list.label}</span>
        {"@ref" in rule ? (
          <TemplateContentView.Ref value={rule} renderRef={renderRef} />
        ) : (
          <span className="rounded bg-surface-2 px-1.5 py-px font-mono text-xs" title={rawAction}>
            {vocabulary ? vocabulary.labelOf(rawAction) : PolicyVocabulary.short(rawAction)}
          </span>
        )}
        {notChecked && (
          <Badge variant="outline" size="xs">
            Not checked
          </Badge>
        )}
      </div>
      {constraints.length > 0 && (
        <div className="mt-2.5 space-y-1.5 border-l-2 border-line pl-3">
          <span className="text-2xs uppercase tracking-wide text-muted-foreground">when</span>
          {constraints.map((c, i) => (
            <TemplateContentView.Constraint
              key={i}
              value={c}
              renderRef={renderRef}
              vocabulary={vocabulary}
            />
          ))}
        </div>
      )}
    </div>
  );
};
