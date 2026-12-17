import { Ban, CheckCircle2, ClipboardList } from "lucide-react";
import { Badge, cn, formatOperator } from "@eunomia/ui";
import { PolicyVocabulary, usePolicyVocabulary } from "shared/src/data/policyVocabulary";

type Json = Record<string, unknown>;
type Rule = Json & {
  action?: unknown;
  constraint?: unknown;
  duty?: unknown;
  assignee?: unknown;
};

export interface OvcClaimItem {
  subjectType: string;
  path: string;
  operator: string;
  rightOperand: unknown;
}

const KINDS = [
  {
    key: "permission",
    label: "Permissions",
    Icon: CheckCircle2,
    tone: "text-success-600 dark:text-success-400",
  },
  {
    key: "prohibition",
    label: "Prohibitions",
    Icon: Ban,
    tone: "text-danger-600 dark:text-danger-400",
  },
  {
    key: "obligation",
    label: "Obligations",
    Icon: ClipboardList,
    tone: "text-warn-600 dark:text-warn-400",
  },
] as const;

const LOGICAL_KEYS: Record<string, string> = {
  and: "All of",
  andSequence: "In sequence",
  or: "Any of",
  xone: "Exactly one of",
};

/** The rules of an ODRL offer or agreement, with OVC claims and commitment markers. */
export function OdrlRulesView({
  policy,
  className,
  vocabulary: givenVocabulary,
}: {
  policy: unknown;
  className?: string;
  vocabulary?: PolicyVocabulary;
}) {
  const loaded = usePolicyVocabulary();
  const vocabulary = givenVocabulary ?? loaded;
  const p = (policy ?? {}) as Json;
  const groups = KINDS.map((k) => ({ ...k, rules: OdrlRulesView.list<Rule>(p[k.key]) })).filter(
    (g) => g.rules.length > 0,
  );

  if (groups.length === 0) {
    return (
      <p className={cn("text-sm text-muted-foreground", className)}>The policy has no rules.</p>
    );
  }

  return (
    <div className={cn("overflow-hidden rounded-lg border border-line", className)}>
      <table className="w-full text-sm">
        <thead className="bg-surface-2 text-left text-xs font-medium text-muted-foreground">
          <tr>
            <th className="w-40 px-3 py-2 font-medium">Rule</th>
            <th className="w-48 px-3 py-2 font-medium">Action</th>
            <th className="px-3 py-2 font-medium">Constraints</th>
          </tr>
        </thead>
        <tbody>
          {groups.flatMap(({ key, label, Icon, tone, rules }) =>
            rules.map((rule, i) => {
              const rawAction = OdrlRulesView.term(rule.action);
              const notChecked = OdrlRulesView.isNotChecked(key, rule, vocabulary);
              return (
                <tr key={`${key}-${i}`} className="border-t border-line align-top">
                  <td className="px-3 py-2.5">
                    <span className={cn("inline-flex items-center gap-1.5 font-medium", tone)}>
                      <Icon className="h-4 w-4" />
                      {label.slice(0, -1)}
                    </span>
                  </td>
                  <td className="px-3 py-2.5">
                    <span className="inline-flex flex-wrap items-center gap-1.5">
                      <span
                        className="rounded-md bg-surface-2 px-2 py-0.5 font-mono text-xs"
                        title={rawAction}
                      >
                        {OdrlRulesView.label(rule.action, vocabulary)}
                      </span>
                      {notChecked && (
                        <Badge
                          variant="outline"
                          size="xs"
                          title="Published and signed as a commitment; not evaluated by the policy engine"
                        >
                          Not checked
                        </Badge>
                      )}
                    </span>
                  </td>
                  <td className="px-3 py-2.5">
                    <OdrlRulesView.Constraints rule={rule} vocabulary={vocabulary} />
                  </td>
                </tr>
              );
            }),
          )}
        </tbody>
      </table>
    </div>
  );
}

OdrlRulesView.list = <T,>(v: unknown): T[] => (v == null ? [] : Array.isArray(v) ? v : [v]) as T[];

/** ODRL terms come as plain strings or as `{ "@id": ... }` / `{ "@value": ... }` nodes. */
OdrlRulesView.term = (v: unknown): string => {
  if (v == null) return "—";
  if (Array.isArray(v)) return v.map(OdrlRulesView.term).join(", ");
  if (typeof v === "object") {
    const o = v as Json;
    return String(o["@id"] ?? o["@value"] ?? o.id ?? JSON.stringify(v));
  }
  return String(v);
};

/** Displays a term or list of terms using package labels when available. */
OdrlRulesView.label = (v: unknown, vocabulary?: PolicyVocabulary): string => {
  if (v == null) return "—";
  if (Array.isArray(v)) return v.map((item) => OdrlRulesView.label(item, vocabulary)).join(", ");
  const raw = OdrlRulesView.term(v);
  return vocabulary ? vocabulary.labelOf(raw) : PolicyVocabulary.short(raw);
};

/** Extracts OVC claim items from `ovc:constraint` on a rule and `ovc:refinement` on its assignee. */
OdrlRulesView.claims = (rule: unknown): OvcClaimItem[] => {
  if (!rule || typeof rule !== "object") return [];
  const r = rule as Rule;
  const rawItems: unknown[] = [];
  for (const [k, v] of Object.entries(r)) {
    if (PolicyVocabulary.key(k) === "ovc:constraint") rawItems.push(...OdrlRulesView.list(v));
  }
  if (r.assignee && typeof r.assignee === "object" && !Array.isArray(r.assignee)) {
    for (const [k, v] of Object.entries(r.assignee as Json)) {
      if (PolicyVocabulary.key(k) === "ovc:refinement") rawItems.push(...OdrlRulesView.list(v));
    }
  }
  const out: OvcClaimItem[] = [];
  for (const item of rawItems) {
    if (!item || typeof item !== "object" || Array.isArray(item)) continue;
    let subjectType = "";
    let path = "";
    let operator = "eq";
    let rightOperand: unknown = "";
    for (const [k, v] of Object.entries(item as Json)) {
      const key = PolicyVocabulary.key(k);
      if (key === "ovc:credentialSubjectType") subjectType = OdrlRulesView.term(v);
      else if (key === "ovc:leftOperand") path = OdrlRulesView.term(v);
      else if (key === "odrl:operator") operator = OdrlRulesView.term(v);
      else if (key === "odrl:rightOperand") rightOperand = v;
    }
    if (subjectType || path) out.push({ subjectType, path, operator, rightOperand });
  }
  return out;
};

/** Whether a rule is a commitment that the policy engine does not evaluate. */
OdrlRulesView.isNotChecked = (kind: string, rule: Rule, vocabulary?: PolicyVocabulary): boolean => {
  if (kind === "obligation") return true;
  if (!vocabulary) return false;
  if (vocabulary.isDeclarative(OdrlRulesView.term(rule.action))) return true;
  const walk = (c: unknown): boolean => {
    if (!c || typeof c !== "object") return false;
    if (Array.isArray(c)) return c.some(walk);
    const obj = c as Json;
    if (
      obj.leftOperand !== undefined &&
      vocabulary.isDeclarative(OdrlRulesView.term(obj.leftOperand))
    )
      return true;
    return Object.keys(LOGICAL_KEYS).some((op) => walk(obj[op]));
  };
  return walk(rule.constraint);
};

OdrlRulesView.Constraints = function Constraints({
  rule,
  vocabulary: givenVocabulary,
}: {
  rule: Rule;
  vocabulary?: PolicyVocabulary;
}) {
  const loaded = usePolicyVocabulary();
  const vocabulary = givenVocabulary ?? loaded;
  const constraints = OdrlRulesView.list<Json>(rule.constraint);
  const claims = OdrlRulesView.claims(rule);
  const duties = OdrlRulesView.list<Rule>(rule.duty);
  if (constraints.length === 0 && claims.length === 0 && duties.length === 0)
    return <span className="text-muted-foreground">Unconstrained</span>;

  const renderConstraint = (c: Json, key: string | number): React.ReactNode => {
    const logical = Object.keys(LOGICAL_KEYS).find((op) => Array.isArray(c[op]));
    if (logical) {
      return (
        <div key={key} className="space-y-1">
          <span className="text-2xs font-medium uppercase text-muted-foreground">
            {LOGICAL_KEYS[logical]}
          </span>
          <div className="flex flex-col gap-1 border-l-2 border-line pl-2.5">
            {(c[logical] as Json[]).map((child, idx) => renderConstraint(child, `${key}-${idx}`))}
          </div>
        </div>
      );
    }
    const rawLeft = OdrlRulesView.term(c.leftOperand);
    const rawOp = OdrlRulesView.term(c.operator);
    const opValue = PolicyVocabulary.value(PolicyVocabulary.key(rawOp));
    const declarative = Boolean(vocabulary?.isDeclarative(rawLeft));
    return (
      <span key={key} className="inline-flex flex-wrap items-center gap-1.5 text-xs">
        <span className="font-mono text-xs text-foreground-300" title={rawLeft}>
          {OdrlRulesView.label(c.leftOperand, vocabulary)}
        </span>
        <span className="text-muted-foreground">{formatOperator(opValue)}</span>
        <span className="font-medium" title={OdrlRulesView.term(c.rightOperand)}>
          {OdrlRulesView.label(c.rightOperand, vocabulary)}
        </span>
        {declarative && (
          <Badge variant="outline" size="xs">
            Not checked
          </Badge>
        )}
      </span>
    );
  };

  return (
    <div className="flex flex-col gap-1.5">
      {constraints.map((c, i) => renderConstraint(c, i))}
      {claims.map((c, i) => {
        const opValue = PolicyVocabulary.value(PolicyVocabulary.key(c.operator));
        return (
          <span key={`ovc-${i}`} className="inline-flex flex-wrap items-center gap-1.5 text-xs">
            <Badge variant="outline" size="xs">
              Claim
            </Badge>
            <span className="font-mono text-xs text-muted-foreground">{c.subjectType}</span>
            <span className="font-mono text-xs text-foreground-300">{c.path}</span>
            <span className="text-muted-foreground">{formatOperator(opValue)}</span>
            <span className="font-medium">{OdrlRulesView.label(c.rightOperand, vocabulary)}</span>
          </span>
        );
      })}
      {duties.map((d, i) => (
        <span key={`d${i}`} className="text-xs text-foreground-300">
          Duty:{" "}
          <span className="font-mono text-xs">{OdrlRulesView.label(d.action, vocabulary)}</span>
        </span>
      ))}
    </div>
  );
};
