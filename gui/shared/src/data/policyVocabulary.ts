/**
 * ODRL terms and constraint forms the agent publishes in `GET /api/v1/admin/extensions`,
 * combining engine pieces with declarative terms from linked vocabulary profiles.
 */

import React, { useMemo } from "react";
import { QueryClient, QueryClientContext } from "@tanstack/react-query";
import { useGetExtensions } from "shared/src/data/orval/extensions/extensions";
import type { ExtensionEntry } from "shared/src/data/orval/model";

/** One action, left operand, right operand choice or operator the agent knows. */
export interface PolicyTerm {
  /** Registry key: `odrl:count`, `eunomia:participant`, `eth:trainModel`. */
  key: string;
  /** Written form: bare for ODRL (`count`), CURIE for core, full IRI for packages. */
  value: string;
  /** Human-readable label from its vocabulary profile. */
  label?: string;
  description: string;
  /** Defined by an extension package rather than `core`. */
  fromPackage?: boolean;
  /** Marked `declarative` in its profile with no engine piece registered for it. */
  declarative?: boolean;
  /** Left operands: value kind (`number`, `dateTime`, `concept`...). */
  kind?: string;
  /** Left operands: context parts they read (`Peer`, `Credentials`, `Usage`...). */
  needs?: string[];
  /** Left operands: operators their profile restricts them to (`odrl:eq`...). */
  operators?: string[];
  /** Left operands: right-operand options proposed by their profile. */
  values?: PolicyTerm[];
  /** Operators: value kinds they compare. */
  accepts?: string[];
  /** Actions: broader action that includes this one. */
  includedIn?: string | null;
  /** Actions: `governance` for capabilities, `contract` for offers and agreements. */
  family?: "governance" | "contract";
}

interface ProfileTermRaw {
  key?: string;
  kind?: string;
  enforcement?: string;
  label?: string;
  definition?: string;
  includedIn?: string | null;
  valueKind?: string;
  operators?: string[];
  values?: string[];
}

export class PolicyVocabulary {
  static readonly ODRL = "http://www.w3.org/ns/odrl/2/";
  static readonly EUNOMIA = "https://w3id.org/eunomia/v1/";
  static readonly OVC = "https://w3id.org/gaia-x/ovc/1/";

  private static readonly NAMESPACES = new Map<string, string>([
    ["odrl", PolicyVocabulary.ODRL],
    ["eunomia", PolicyVocabulary.EUNOMIA],
    ["ovc", PolicyVocabulary.OVC],
  ]);

  /** Kind groups an agent built before concrete `accepts` publishes, by the kinds they hold. */
  static readonly KIND_GROUPS: Record<string, string[]> = {
    Ordered: ["number", "dateTime", "duration"],
    Listable: ["number", "text", "concept"],
    Any: ["number", "dateTime", "duration", "text", "bool", "concept"],
  };

  /** Capabilities, for an agent built before actions publish their family. */
  static readonly GOVERNANCE_ACTIONS = ["eunomia:discover", "eunomia:negotiate"];

  /** Context parts known before an offer exists: all governance may read. */
  static readonly GOVERNANCE_CONTEXT = ["Clock", "Peer", "Credentials", "Claims", "Dataspace"];

  readonly namespaces: Record<string, string>;
  readonly actions: PolicyTerm[];
  readonly leftOperands: PolicyTerm[];
  readonly operators: PolicyTerm[];
  readonly rightOperands: PolicyTerm[];
  readonly hasOvc: boolean;
  readonly hasCommitments: boolean;

  constructor(entries: ExtensionEntry[]) {
    const namespaces: Record<string, string> = {
      odrl: PolicyVocabulary.ODRL,
      eunomia: PolicyVocabulary.EUNOMIA,
      ovc: PolicyVocabulary.OVC,
    };
    const vocabEntries = [
      ...entries.filter((e) => e.point === "policy.vocabulary" && e.origin === "core"),
      ...entries.filter((e) => e.point === "policy.vocabulary" && e.origin !== "core"),
    ];
    const profileTerms = new Map<string, { origin: string; raw: ProfileTermRaw }>();
    for (const entry of vocabEntries) {
      const details = (entry.details ?? {}) as {
        namespaces?: Record<string, unknown>;
        terms?: ProfileTermRaw[];
      };
      for (const [prefix, ns] of Object.entries(details.namespaces ?? {})) {
        if (typeof ns === "string") {
          namespaces[prefix] = ns;
          PolicyVocabulary.NAMESPACES.set(prefix, ns);
        }
      }
      for (const raw of Array.isArray(details.terms) ? details.terms : []) {
        if (typeof raw.key === "string" && !profileTerms.has(raw.key)) {
          profileTerms.set(raw.key, { origin: entry.origin, raw });
        }
      }
    }
    this.namespaces = namespaces;

    const rightMap = new Map<string, PolicyTerm>();
    for (const [key, { origin, raw }] of profileTerms) {
      if (raw.kind !== "right_operand") continue;
      const fromPackage = origin !== "core";
      rightMap.set(key, {
        key,
        value: PolicyVocabulary.written(key, fromPackage, namespaces),
        label: raw.label,
        description: raw.definition ?? raw.label ?? key,
        fromPackage,
      });
    }
    this.rightOperands = [...rightMap.values()];

    const resolveValues = (raw: ProfileTermRaw | undefined, fromPackage: boolean) => {
      if (!raw?.values?.length) return undefined;
      return raw.values.map(
        (v) =>
          rightMap.get(v) ?? {
            key: v,
            value: PolicyVocabulary.written(v, fromPackage, namespaces),
            label: v,
            description: v,
            fromPackage,
          },
      );
    };

    const pieces = (point: string): Map<string, PolicyTerm> => {
      const found = new Map<string, PolicyTerm>();
      for (const e of entries.filter((x) => x.point === point)) {
        const details = (e.details ?? {}) as Record<string, unknown>;
        const prof = profileTerms.get(e.key);
        const fromPackage = e.origin !== "core" || (prof ? prof.origin !== "core" : false);
        found.set(e.key, {
          key: e.key,
          value: PolicyVocabulary.written(e.key, fromPackage, namespaces),
          label: prof?.raw.label,
          description: e.description || prof?.raw.definition || e.key,
          fromPackage,
          declarative: false,
          kind:
            typeof details.kind === "string"
              ? details.kind
              : typeof prof?.raw.valueKind === "string"
                ? prof.raw.valueKind
                : undefined,
          needs: Array.isArray(details.needs) ? (details.needs as string[]) : undefined,
          values: resolveValues(prof?.raw, fromPackage),
          accepts: Array.isArray(details.accepts)
            ? (details.accepts as string[]).flatMap((k) => PolicyVocabulary.kinds(k))
            : undefined,
          includedIn: (details.includedIn as string | null | undefined) ?? prof?.raw.includedIn,
          family:
            details.family === "governance" || details.family === "contract"
              ? details.family
              : undefined,
        });
      }
      return found;
    };

    const actionMap = pieces("policy.action");
    const operandMap = pieces("policy.left_operand");
    const operatorMap = pieces("policy.operator");

    for (const [key, { origin, raw }] of profileTerms) {
      if (raw.enforcement !== "declarative") continue;
      const fromPackage = origin !== "core";
      if (raw.kind === "action" && !actionMap.has(key)) {
        actionMap.set(key, {
          key,
          value: PolicyVocabulary.written(key, fromPackage, namespaces),
          label: raw.label,
          description: raw.definition ?? raw.label ?? key,
          fromPackage,
          declarative: true,
          includedIn: raw.includedIn,
          family: "contract",
        });
      } else if (raw.kind === "left_operand" && !operandMap.has(key)) {
        operandMap.set(key, {
          key,
          value: PolicyVocabulary.written(key, fromPackage, namespaces),
          label: raw.label,
          description: raw.definition ?? raw.label ?? key,
          fromPackage,
          declarative: true,
          kind: typeof raw.valueKind === "string" ? raw.valueKind : undefined,
          operators: Array.isArray(raw.operators)
            ? raw.operators.map((o) => PolicyVocabulary.key(o, namespaces))
            : undefined,
          values: resolveValues(raw, fromPackage),
        });
      }
    }

    const byLabel = (a: PolicyTerm, b: PolicyTerm) =>
      PolicyVocabulary.display(a).localeCompare(PolicyVocabulary.display(b));
    this.actions = [...actionMap.values()].sort(byLabel);
    this.leftOperands = [...operandMap.values()].sort(byLabel);
    this.operators = [...operatorMap.values()].sort((a, b) => a.value.localeCompare(b.value));
    this.hasOvc = entries.some(
      (e) =>
        e.point === "policy.constraint_form" &&
        PolicyVocabulary.key(e.key, namespaces) === "ovc:constraint",
    );
    this.hasCommitments =
      this.actions.some((t) => t.declarative) || this.leftOperands.some((t) => t.declarative);
  }

  /** Concrete value kinds of a single kind or a legacy kind group (`Ordered`). */
  static kinds(kind: string): string[] {
    const group = PolicyVocabulary.KIND_GROUPS[kind];
    if (group) return group;
    return [kind.charAt(0).toLowerCase() + kind.slice(1)];
  }

  private static entriesOf(namespaces?: Record<string, string>): [string, string][] {
    const merged = new Map(PolicyVocabulary.NAMESPACES);
    for (const [p, ns] of Object.entries(namespaces ?? {})) merged.set(p, ns);
    return [...merged.entries()].sort((a, b) => b[1].length - a[1].length);
  }

  /** Registry key of a term written bare (`count`), as a CURIE or as a full IRI. */
  static key(term: string, namespaces?: Record<string, string>): string {
    for (const [prefix, ns] of PolicyVocabulary.entriesOf(namespaces)) {
      if (term.startsWith(ns)) return `${prefix}:${term.slice(ns.length)}`;
    }
    return term.includes(":") ? term : `odrl:${term}`;
  }

  /** Compact form of a core key (`odrl:count` -> `count`). */
  static value(key: string): string {
    return key.startsWith("odrl:") ? key.slice("odrl:".length) : key;
  }

  /** Written form for ODRL JSON-LD: full IRI for package terms, compact for core. */
  static written(key: string, fromPackage = false, namespaces?: Record<string, string>): string {
    if (key.startsWith("odrl:")) return PolicyVocabulary.value(key);
    if (fromPackage || !key.startsWith("eunomia:")) {
      return PolicyVocabulary.iri(key, namespaces);
    }
    return key;
  }

  /** Full IRI of a key when its prefix namespace is known. */
  static iri(key: string, namespaces?: Record<string, string>): string {
    if (/^https?:\/\//.test(key)) return key;
    const colon = key.indexOf(":");
    if (colon === -1) return key;
    const prefix = key.slice(0, colon);
    const ns = namespaces?.[prefix] ?? PolicyVocabulary.NAMESPACES.get(prefix);
    return ns ? ns + key.slice(colon + 1) : key;
  }

  /** Label shown in selectors and views: package terms use their profile label. */
  static display(term: PolicyTerm): string {
    if (term.fromPackage) return term.label ?? term.key;
    return term.value;
  }

  /** Compact fallback when no loaded vocabulary entry matches `raw`. */
  static short(raw: string, namespaces?: Record<string, string>): string {
    if (!raw || raw.startsWith("$")) return raw;
    const key = PolicyVocabulary.key(raw, namespaces);
    if (key.startsWith("http://") || key.startsWith("https://")) return raw;
    return PolicyVocabulary.value(key);
  }

  /** Whether an action is a governance capability rather than a contract action. */
  static isCapability(term: PolicyTerm): boolean {
    return term.family
      ? term.family === "governance"
      : PolicyVocabulary.GOVERNANCE_ACTIONS.includes(term.key);
  }

  /** Actions available to a rule: technical contract actions, capabilities, or commitments too. */
  actionsFor(scope: "offer" | "governance" | "commitment"): PolicyTerm[] {
    const capability = PolicyVocabulary.isCapability;
    if (scope === "governance") return this.actions.filter((t) => capability(t) && !t.declarative);
    if (scope === "commitment") return this.actions.filter((t) => !capability(t));
    return this.actions.filter((t) => !capability(t) && !t.declarative);
  }

  /** Left operands available to a condition: declarative ones only in prohibitions/obligations. */
  leftOperandsFor(scope: "decided" | "commitment" = "decided"): PolicyTerm[] {
    return scope === "commitment"
      ? this.leftOperands
      : this.leftOperands.filter((t) => !t.declarative);
  }

  action(term: string): PolicyTerm | undefined {
    const key = PolicyVocabulary.key(term, this.namespaces);
    return this.actions.find((t) => t.key === key);
  }

  leftOperand(term: string): PolicyTerm | undefined {
    const key = PolicyVocabulary.key(term, this.namespaces);
    return this.leftOperands.find((t) => t.key === key);
  }

  term(raw: string): PolicyTerm | undefined {
    const key = PolicyVocabulary.key(raw, this.namespaces);
    return (
      this.actions.find((t) => t.key === key) ??
      this.leftOperands.find((t) => t.key === key) ??
      this.rightOperands.find((t) => t.key === key) ??
      this.operators.find((t) => t.key === key)
    );
  }

  /** Human-readable name for any action, operand or right-operand concept. */
  labelOf(raw: string): string {
    if (!raw || raw.startsWith("$")) return raw;
    const key = PolicyVocabulary.key(raw, this.namespaces);
    const right = this.rightOperands.find((t) => t.key === key);
    if (right) return right.label ?? right.value;
    const found = this.term(raw);
    if (found) return PolicyVocabulary.display(found);
    return PolicyVocabulary.short(raw, this.namespaces);
  }

  /** Whether `raw` is a declarative action or left operand with no engine piece. */
  isDeclarative(raw: string): boolean {
    if (!raw) return false;
    return Boolean(this.action(raw)?.declarative || this.leftOperand(raw)?.declarative);
  }

  /** Whether governance may measure a left operand; declarative operands never decide. */
  governs(term: string): boolean {
    const operand = this.leftOperand(term);
    if (!operand || operand.declarative) return false;
    return (operand.needs ?? []).every((part) =>
      PolicyVocabulary.GOVERNANCE_CONTEXT.includes(part),
    );
  }

  /** Operators that compare what `leftOperand` measures, respecting profile restrictions. */
  operatorsFor(leftOperand: string): PolicyTerm[] {
    const operand = this.leftOperand(leftOperand);
    const kind = operand?.kind;
    return this.operators.filter((t) => {
      if (kind && t.accepts && !t.accepts.includes(kind)) return false;
      if (operand?.declarative && operand.operators?.length) {
        return operand.operators.includes(t.key);
      }
      return true;
    });
  }

  /** Whether `term` is one of `among`, written in any form. */
  static knows(among: PolicyTerm[], term: string): boolean {
    const key = PolicyVocabulary.key(term);
    return among.some((t) => t.key === key);
  }

  /** Input placeholder for the right operand of `kind`. */
  static placeholder(kind?: string): string {
    switch (kind) {
      case "number":
        return "a number, e.g. 10";
      case "dateTime":
        return "an instant, e.g. 2030-12-31T23:59:59Z";
      case "duration":
        return "a duration, e.g. P30D";
      case "bool":
        return "true or false";
      case "concept":
        return "an IRI or DID";
      default:
        return "value";
    }
  }
}

const FALLBACK_CLIENT = new QueryClient({ defaultOptions: { queries: { retry: false } } });

/** The agent's policy vocabulary; `undefined` while loading or outside a QueryClientProvider. */
export function usePolicyVocabulary(): PolicyVocabulary | undefined {
  const client = React.useContext(QueryClientContext);
  const { data } = useGetExtensions(
    { query: { staleTime: 5 * 60_000, enabled: Boolean(client) } },
    client ?? FALLBACK_CLIENT,
  );
  return useMemo(
    () => (data?.status === 200 ? new PolicyVocabulary(data.data.entries ?? []) : undefined),
    [data],
  );
}
