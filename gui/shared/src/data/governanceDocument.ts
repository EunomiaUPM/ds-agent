/**
 * governanceDocument.ts
 *
 * The governance of a resource as the policy canvas shows it: every rule grants one capability,
 * and meeting any rule of a capability is enough.
 */

import {
  PolicyTreeOps,
  type ConstraintNode,
  type PolicyTree,
  type RuleNode,
} from "shared/src/components/policy/builder/policyTree";
import type { PolicyTemplateDto } from "shared/src/data/orval/model";
import { PolicyTemplateApi } from "shared/src/data/policyTemplateApi";
import { PolicyVocabulary } from "shared/src/data/policyVocabulary";

type Json = Record<string, unknown>;

const PARTICIPANT = "eunomia:participant";
const CREDENTIAL = "eunomia:credentialType";

export class GovernanceDocument {
  static readonly SEE = "eunomia:discover";
  /** Whoever may negotiate also sees the resource. */
  static readonly NEGOTIATE = "eunomia:negotiate";

  /** What no governance grants: everyone sees it and may negotiate it. */
  static open(): PolicyTree {
    return PolicyTreeOps.insert(
      PolicyTreeOps.empty(),
      { kind: "lane", list: "permission", action: GovernanceDocument.NEGOTIATE },
      PolicyTreeOps.block("rule"),
    );
  }

  /** The canvas of a stored policy; none when it says what no library piece does. */
  static read(content: unknown, templates: PolicyTemplateDto[]): PolicyTree | null {
    const doc = (content ?? {}) as Json;
    if ([doc.prohibition, doc.obligation].some((l) => GovernanceDocument.list(l).length > 0)) {
      return null;
    }
    let tree = PolicyTreeOps.empty();
    for (const rule of GovernanceDocument.list(doc.permission) as Json[]) {
      const action = PolicyVocabulary.key(PolicyTreeOps.text(rule.action) ?? "");
      const known = [GovernanceDocument.SEE, GovernanceDocument.NEGOTIATE].includes(action);
      const plain = Object.keys(rule).every((k) => ["action", "constraint", "@type"].includes(k));
      const pieces = GovernanceDocument.list(rule.constraint).map((c) =>
        PolicyTreeOps.recognise(c, templates),
      );
      if (!known || !plain || pieces.some((p) => !p)) return null;
      const node = { ...PolicyTreeOps.block("rule"), constraints: pieces } as RuleNode;
      tree = PolicyTreeOps.insert(tree, { kind: "lane", list: "permission", action }, node);
    }
    return tree;
  }

  /** The document to store, from the ODRL the agent composed. */
  static write(odrl?: unknown): Json {
    return { permission: GovernanceDocument.list((odrl as Json | undefined)?.permission) };
  }

  /** The rules that grant a capability. */
  static rules(tree: PolicyTree, action: string): RuleNode[] {
    return tree.permission.filter((r): r is RuleNode => r.type === "rule" && r.action === action);
  }

  /** The credential types any ODRL document names, to suggest them again. */
  static credentialTypes(document: unknown): string[] {
    const named = new Set<string>();
    const walk = (value: unknown) => {
      if (!value || typeof value !== "object") return;
      const { leftOperand, rightOperand } = value as Json;
      if (PolicyVocabulary.key(PolicyTreeOps.text(leftOperand) ?? "") === CREDENTIAL) {
        for (const type of GovernanceDocument.list(rightOperand).map(PolicyTreeOps.text)) {
          if (type && !type.startsWith("$")) named.add(type);
        }
      }
      Object.values(value).forEach(walk);
    };
    walk(document);
    return [...named].sort();
  }

  /** What the canvas grants, in one or two sentences. */
  static summary(tree: PolicyTree): string {
    const see = GovernanceDocument.rules(tree, GovernanceDocument.SEE);
    const negotiate = GovernanceDocument.rules(tree, GovernanceDocument.NEGOTIATE);
    const everyone = (rules: RuleNode[]) => rules.some((r) => r.constraints.length === 0);
    if (everyone(negotiate)) return "Every participant sees it and may negotiate it.";
    if (see.length + negotiate.length === 0) return "Nobody sees it or may negotiate it.";
    const negotiated =
      negotiate.length > 0
        ? `Negotiated by ${GovernanceDocument.who(negotiate)}`
        : "Nobody may negotiate it";
    if (see.length === 0) return `${negotiated}. To anyone else it does not exist.`;
    if (everyone(see)) return `${negotiated}; every participant sees it.`;
    return `${negotiated}; seen by ${GovernanceDocument.who(see)}. To anyone else it does not exist.`;
  }

  private static who(rules: RuleNode[]): string {
    return rules.map((r) => GovernanceDocument.describe(r)).join(", or ");
  }

  /** Whom a rule grants to: who they are, what they hold and what else must be true. */
  private static describe(rule: RuleNode): string {
    const about = (operand: string) =>
      rule.constraints.filter((c) => GovernanceDocument.operand(c) === operand);
    const named = about(PARTICIPANT).map((c) => {
      const ids = GovernanceDocument.values(c);
      return ids.length > 2 ? `${ids.length} named participants` : ids.join(" or ");
    });
    const held = about(CREDENTIAL).map((c) => {
      const types = GovernanceDocument.values(c);
      return types.length > 1 ? `one of ${types.join(" or ")}` : (types[0] ?? "a credential");
    });
    const others = rule.constraints
      .filter((c) => ![PARTICIPANT, CREDENTIAL].includes(GovernanceDocument.operand(c)))
      .map((c) =>
        c.type === "ref" && c.template
          ? `“${PolicyTemplateApi.title(c.template)}”`
          : "another condition",
      );
    const who = named.length > 0 ? named.join(" and ") : held.length > 0 ? "" : "every participant";
    const holding =
      held.length > 0 ? `${who ? " holding" : "holders of"} ${held.join(" and ")}` : "";
    return `${who}${holding}${others.length > 0 ? ` while ${others.join(" and ")} holds` : ""}`;
  }

  /** The left operand of a library piece. */
  private static operand(node: ConstraintNode): string {
    const piece = node.type === "ref" ? ((node.template?.content ?? {}) as Json) : {};
    return PolicyVocabulary.key(PolicyTreeOps.text(piece.leftOperand) ?? "");
  }

  private static values(node: ConstraintNode): string[] {
    if (node.type !== "ref") return [];
    return Object.values(node.values)
      .flat()
      .flatMap((v) => (v === undefined || v === "" ? [] : [String(v)]));
  }

  /** JSON-LD writes a single value bare, so one and many read the same. */
  private static list(value: unknown): unknown[] {
    if (value === undefined || value === null) return [];
    return Array.isArray(value) ? value : [value];
  }
}
