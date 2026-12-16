/**
 * policyVocabulary.ts
 *
 * The ODRL terms the agent's policy engine evaluates, read from `GET /api/v1/admin/extensions`.
 * Editors offer only these, so a policy never names a term the agent would refuse to compile.
 */

import { useMemo } from "react";
import { useGetExtensions } from "shared/src/data/orval/extensions/extensions";
import type { ExtensionEntry } from "shared/src/data/orval/model";

/** One action, left operand or operator the engine knows. */
export interface PolicyTerm {
  /** Registry key: `odrl:count`, `eunomia:httpMethod`. */
  key: string;
  /** How editors write it: ODRL terms bare (`count`), the rest as CURIEs. */
  value: string;
  description: string;
  /** Left operands: what they measure (`number`, `dateTime`...). */
  kind?: string;
  /** Left operands: the parts of the context they read (`Peer`, `Credentials`, `Usage`...). */
  needs?: string[];
  /** Operators: the kinds they compare. */
  accepts?: string[];
  /** Actions: the action that includes this one. */
  includedIn?: string | null;
  /** Actions: `governance` for capabilities (discover, negotiate), `contract` for the rest. */
  family?: "governance" | "contract";
}

export class PolicyVocabulary {
  static readonly ODRL = "http://www.w3.org/ns/odrl/2/";
  static readonly EUNOMIA = "https://w3id.org/eunomia/v1/";
  /** Kind groups an agent built before concrete `accepts` publishes, by the kinds they hold. */
  static readonly KIND_GROUPS: Record<string, string[]> = {
    Ordered: ["number", "dateTime", "duration"],
    Listable: ["number", "text", "concept"],
    Any: ["number", "dateTime", "duration", "text", "bool", "concept"],
  };
  /** Capabilities, for an agent built before actions publish their family. */
  static readonly GOVERNANCE_ACTIONS = ["eunomia:discover", "eunomia:negotiate"];

  /** What is known of a participant before there is an offer: all governance may read. */
  static readonly GOVERNANCE_CONTEXT = ["Clock", "Peer", "Credentials", "Dataspace"];

  readonly actions: PolicyTerm[];
  readonly leftOperands: PolicyTerm[];
  readonly operators: PolicyTerm[];

  constructor(entries: ExtensionEntry[]) {
    const terms = (point: string) =>
      entries
        .filter((e) => e.point === point)
        .map((e): PolicyTerm => {
          const details = (e.details ?? {}) as Record<string, unknown>;
          return {
            key: e.key,
            value: PolicyVocabulary.value(e.key),
            description: e.description,
            kind: typeof details.kind === "string" ? details.kind : undefined,
            needs: Array.isArray(details.needs) ? (details.needs as string[]) : undefined,
            accepts: Array.isArray(details.accepts)
              ? (details.accepts as string[]).flatMap((k) => PolicyVocabulary.kinds(k))
              : undefined,
            includedIn: details.includedIn as string | null | undefined,
            family:
              details.family === "governance" || details.family === "contract"
                ? details.family
                : undefined,
          };
        })
        .sort((a, b) => a.value.localeCompare(b.value));
    this.actions = terms("policy.action");
    this.leftOperands = terms("policy.left_operand");
    this.operators = terms("policy.operator");
  }

  /** The concrete kinds of `kind`, which may be a group (`Ordered`) or a single kind. */
  static kinds(kind: string): string[] {
    const group = PolicyVocabulary.KIND_GROUPS[kind];
    if (group) return group;
    return [kind.charAt(0).toLowerCase() + kind.slice(1)];
  }

  /** The registry key of a term written in any form: `count`, `odrl:count` or its IRI. */
  static key(term: string): string {
    if (term.startsWith(PolicyVocabulary.ODRL))
      return `odrl:${term.slice(PolicyVocabulary.ODRL.length)}`;
    if (term.startsWith(PolicyVocabulary.EUNOMIA))
      return `eunomia:${term.slice(PolicyVocabulary.EUNOMIA.length)}`;
    return term.includes(":") ? term : `odrl:${term}`;
  }

  /** How editors write a key. */
  static value(key: string): string {
    return key.startsWith("odrl:") ? key.slice("odrl:".length) : key;
  }

  /** The full IRI of a key, for editors that write IRIs. */
  static iri(key: string): string {
    if (key.startsWith("odrl:")) return PolicyVocabulary.ODRL + key.slice("odrl:".length);
    if (key.startsWith("eunomia:")) return PolicyVocabulary.EUNOMIA + key.slice("eunomia:".length);
    return key;
  }

  /** Whether an action is a governance capability rather than a contract action. */
  static isCapability(term: PolicyTerm): boolean {
    return term.family
      ? term.family === "governance"
      : PolicyVocabulary.GOVERNANCE_ACTIONS.includes(term.key);
  }

  /** Actions an offer (or, with `governance`, a governance policy) may grant. */
  actionsFor(scope: "offer" | "governance"): PolicyTerm[] {
    const capability = PolicyVocabulary.isCapability;
    return this.actions.filter((t) => (scope === "governance" ? capability(t) : !capability(t)));
  }

  leftOperand(term: string): PolicyTerm | undefined {
    const key = PolicyVocabulary.key(term);
    return this.leftOperands.find((t) => t.key === key);
  }

  /** Whether governance may measure a left operand; one whose needs are not told is let through. */
  governs(term: string): boolean {
    const operand = this.leftOperand(term);
    if (!operand) return false;
    return (operand.needs ?? []).every((part) =>
      PolicyVocabulary.GOVERNANCE_CONTEXT.includes(part),
    );
  }

  /** Operators that compare what `leftOperand` measures; all of them while none is chosen. */
  operatorsFor(leftOperand: string): PolicyTerm[] {
    const kind = this.leftOperand(leftOperand)?.kind;
    if (!kind) return this.operators;
    return this.operators.filter((t) => !t.accepts || t.accepts.includes(kind));
  }

  /** Whether `term` is one of `among`, written in any form. */
  static knows(among: PolicyTerm[], term: string): boolean {
    const key = PolicyVocabulary.key(term);
    return among.some((t) => t.key === key);
  }

  /** A hint for the right operand of a left operand. */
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

/** The engine's vocabulary; `undefined` while it loads or if the agent does not answer. */
export function usePolicyVocabulary(): PolicyVocabulary | undefined {
  const { data } = useGetExtensions({ query: { staleTime: 5 * 60_000 } });
  return useMemo(
    () => (data?.status === 200 ? new PolicyVocabulary(data.data.entries ?? []) : undefined),
    [data],
  );
}
