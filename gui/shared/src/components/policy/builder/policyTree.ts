// The policy being built on the canvas: rules, conditions, credential claims and library pieces,
// the drag-and-drop operations, and conversions to and from ODRL and template content.

import { PolicyTemplateApi, type ParameterValues } from "shared/src/data/policyTemplateApi";
import { PolicyVocabulary } from "shared/src/data/policyVocabulary";
import type {
  ClauseRules,
  PolicyPart,
  PolicyTemplateDto,
  PolicyTemplateKind,
  PolicyTemplateParameterDefinition,
} from "shared/src/data/orval/model";

export type ListKey = "permission" | "prohibition" | "obligation";
export const LISTS: ListKey[] = ["permission", "prohibition", "obligation"];
export type LogicalOp = "and" | "or" | "xone" | "andSequence";
export const LOGICAL_OPS: LogicalOp[] = ["and", "or", "xone", "andSequence"];
export type BlockKind = "rule" | "commitment" | "atomic" | "claim" | LogicalOp;

export const OVC_CONSTRAINT = `${PolicyVocabulary.OVC}constraint`;
export const OVC_LEFT_OPERAND = `${PolicyVocabulary.OVC}leftOperand`;
export const OVC_SUBJECT_TYPE = `${PolicyVocabulary.OVC}credentialSubjectType`;

/** A library piece placed on the canvas, with its values and exposed template parameters. */
export interface RefNode {
  id: string;
  type: "ref";
  reference: string;
  template?: PolicyTemplateDto;
  values: ParameterValues;
  exposed: Record<string, string>;
}
export interface AtomicNode {
  id: string;
  type: "atomic";
  leftOperand: string;
  operator: string;
  rightOperand: string;
}
export interface ClaimNode {
  id: string;
  type: "claim";
  credentialType: string;
  path: string;
  operator: string;
  rightOperand: string;
}
export interface LogicalNode {
  id: string;
  type: "logical";
  op: LogicalOp;
  children: ConstraintNode[];
}
export type ConstraintNode = RefNode | AtomicNode | ClaimNode | LogicalNode;
export interface RuleNode {
  id: string;
  type: "rule";
  action: string;
  constraints: ConstraintNode[];
  /** Marks a commitment rule block so it cannot be placed in permissions. */
  commitment?: boolean;
  /** Package members this editor does not edit, preserved when saving. */
  extra?: Record<string, unknown>;
}
export type RuleItem = RuleNode | RefNode;

/** Everything on the canvas; `extra` preserves unknown package members on clauses or policies. */
export interface PolicyTree {
  include: RefNode[];
  permission: RuleItem[];
  prohibition: RuleItem[];
  obligation: RuleItem[];
  joins: Record<ListKey, RefNode[]>;
  constraints: ConstraintNode[];
  extra?: Record<string, unknown>;
}

/** Where something can be dropped. */
export type Zone =
  | { kind: "include" }
  /** With an `action`, every rule of the lane has it: governance keeps one lane per capability. */
  | { kind: "lane"; list: ListKey; action?: string }
  | { kind: "joins"; list: ListKey }
  | { kind: "constraints"; owner?: string; group?: boolean };

/** What is being dragged: a library piece, a blank block or something already on the canvas. */
export type Dragged =
  | { source: "library"; reference: string }
  | { source: "block"; block: BlockKind }
  | { source: "node"; id: string };

/** A policy of the connector: an offer, the governance of a resource or the clauses of a catalog. */
export type PolicyMode = "offer" | "governance" | "clauses";
const POLICY_MODES: string[] = ["offer", "governance", "clauses"] satisfies PolicyMode[];
/** What the canvas is for: a policy, or a template of a kind. */
export type BuilderMode = PolicyMode | PolicyTemplateKind;

export interface RefusalContext {
  tree?: PolicyTree;
  mode?: BuilderMode;
  vocabulary?: PolicyVocabulary;
}

type Library = Map<string, PolicyTemplateDto>;
type Json = Record<string, unknown>;

let counter = 0;
const nextId = () => `n${++counter}`;

const asList = (v: unknown): unknown[] => (v == null ? [] : Array.isArray(v) ? v : [v]);

export const PolicyTreeOps = {
  empty(): PolicyTree {
    return {
      include: [],
      permission: [],
      prohibition: [],
      obligation: [],
      joins: { permission: [], prohibition: [], obligation: [] },
      constraints: [],
    };
  },

  /** The kind of a library piece. */
  kind(template?: PolicyTemplateDto): PolicyTemplateKind {
    return template?.kind ?? "policy";
  },

  /** The rule list a rule piece belongs to. */
  ruleList(template?: PolicyTemplateDto): ListKey | undefined {
    const content = (template?.content ?? {}) as Json;
    return LISTS.find((l) => l in content);
  },

  ref(template: PolicyTemplateDto): RefNode {
    return {
      id: nextId(),
      type: "ref",
      reference: PolicyTemplateApi.reference(template),
      template,
      values: PolicyTemplateApi.defaults(template.parameters),
      exposed: {},
    };
  },

  block(block: BlockKind): RuleNode | ConstraintNode {
    if (block === "rule") return { id: nextId(), type: "rule", action: "use", constraints: [] };
    if (block === "commitment")
      return { id: nextId(), type: "rule", action: "", constraints: [], commitment: true };
    if (block === "atomic")
      return { id: nextId(), type: "atomic", leftOperand: "", operator: "eq", rightOperand: "" };
    if (block === "claim")
      return {
        id: nextId(),
        type: "claim",
        credentialType: "",
        path: "",
        operator: "eq",
        rightOperand: "",
      };
    return { id: nextId(), type: "logical", op: block, children: [] };
  },

  /** Whether the canvas writes a template, whose values may be asked for later. */
  authoring(mode: BuilderMode): boolean {
    return !POLICY_MODES.includes(mode);
  },

  /** Whether `node` carries a commitment flag or a declarative term. */
  hasDeclarative(node: RuleNode | ConstraintNode, vocabulary?: PolicyVocabulary): boolean {
    if (node.type === "rule") {
      return (
        Boolean(node.commitment) ||
        Boolean(vocabulary?.isDeclarative(node.action)) ||
        node.constraints.some((c) => PolicyTreeOps.hasDeclarative(c, vocabulary))
      );
    }
    if (!vocabulary) return false;
    if (node.type === "atomic") return vocabulary.isDeclarative(node.leftOperand);
    if (node.type === "logical")
      return node.children.some((c) => PolicyTreeOps.hasDeclarative(c, vocabulary));
    if (node.type === "ref") {
      const walk = (v: unknown): boolean => {
        if (!v || typeof v !== "object") return false;
        if (Array.isArray(v)) return v.some(walk);
        const o = v as Json;
        const action = PolicyTreeOps.text(o.action);
        const left = PolicyTreeOps.text(o.leftOperand);
        if (
          (action && vocabulary.isDeclarative(action)) ||
          (left && vocabulary.isDeclarative(left))
        )
          return true;
        return Object.values(o).some(walk);
      };
      return walk(node.template?.content);
    }
    return false;
  },

  /** Which rule list owns node `id`, when `id` is a rule in one of the three lists. */
  ownerList(tree: PolicyTree | undefined, id: string | undefined): ListKey | undefined {
    if (!tree || !id) return undefined;
    return LISTS.find((l) => tree[l].some((r) => r.id === id));
  },

  /** Why `node` cannot go in `zone`, or nothing when it can. */
  refusal(
    zone: Zone,
    node: RuleNode | ConstraintNode,
    context?: RefusalContext,
  ): string | undefined {
    const kind = node.type === "ref" ? PolicyTreeOps.kind(node.template) : undefined;
    const declarative = PolicyTreeOps.hasDeclarative(node, context?.vocabulary);
    switch (zone.kind) {
      case "include":
        return kind === "policy" ? undefined : "Only whole policies are included here.";
      case "joins":
        if (kind !== "constraint") return "Only constraint pieces join every rule.";
        if (zone.list === "permission" && declarative)
          return "Declarative terms only go in prohibitions and obligations.";
        return undefined;
      case "lane":
        if (node.type === "rule") {
          if (zone.list === "permission" && declarative)
            return "Commitments only go in prohibitions and obligations.";
          return undefined;
        }
        if (zone.action) {
          if (declarative) return "Governance does not admit commitments.";
          return kind === "constraint" || node.type === "claim"
            ? undefined
            : "Drop a condition or an alternative here.";
        }
        if (kind === "rule")
          return PolicyTreeOps.ruleList(node.type === "ref" ? node.template : undefined) ===
            zone.list
            ? undefined
            : `That rule is not a ${zone.list}.`;
        if (kind === "policy") return "Drop whole policies on Included policies.";
        return "Conditions go inside a rule.";
      case "constraints": {
        if (node.type === "rule")
          return "Rules go in a permission, prohibition or obligation list.";
        if (node.type === "ref" && kind !== "constraint") return "Only constraint pieces go here.";
        const owner =
          zone.owner && context?.tree ? PolicyTreeOps.find(context.tree, zone.owner) : undefined;
        const inGroup = Boolean(zone.group || owner?.type === "logical");
        if (node.type === "claim") {
          if (inGroup) return "Credential claims go directly on a rule, not inside a group.";
          if (!zone.owner && context?.mode === "constraint")
            return "A constraint template cannot hold a credential claim.";
        }
        if (declarative) {
          const list = PolicyTreeOps.ownerList(context?.tree, zone.owner);
          if (
            context?.mode === "governance" ||
            (!zone.owner && context?.mode === "clauses") ||
            list === "permission"
          )
            return "Declarative terms only go in prohibitions and obligations.";
        }
        return undefined;
      }
    }
  },

  /** The node with that id, wherever it is. */
  find(tree: PolicyTree, id: string): RuleNode | ConstraintNode | undefined {
    return PolicyTreeOps.remove(tree, id)[1];
  },

  /** Whether `id` is the node or sits inside it. */
  contains(node: RuleNode | ConstraintNode, id: string): boolean {
    if (node.id === id) return true;
    const children =
      node.type === "rule" ? node.constraints : node.type === "logical" ? node.children : [];
    return children.some((c) => PolicyTreeOps.contains(c, id));
  },

  /** A copy of the tree without the node, and the node; nothing removed when it is not there. */
  remove(tree: PolicyTree, id: string): [PolicyTree, RuleNode | ConstraintNode | undefined] {
    let found: RuleNode | ConstraintNode | undefined;
    const fromConstraints = (list: ConstraintNode[]): ConstraintNode[] =>
      list
        .filter((c) => (c.id === id ? ((found = c), false) : true))
        .map((c) => (c.type === "logical" ? { ...c, children: fromConstraints(c.children) } : c));
    const fromRules = (list: RuleItem[]): RuleItem[] =>
      list
        .filter((r) => (r.id === id ? ((found = r), false) : true))
        .map((r) =>
          r.type === "rule" ? { ...r, constraints: fromConstraints(r.constraints) } : r,
        );
    const next: PolicyTree = {
      ...(tree.extra && { extra: tree.extra }),
      include: tree.include.filter((r) => (r.id === id ? ((found = r), false) : true)),
      permission: fromRules(tree.permission),
      prohibition: fromRules(tree.prohibition),
      obligation: fromRules(tree.obligation),
      joins: {
        permission: tree.joins.permission.filter((r) =>
          r.id === id ? ((found = r), false) : true,
        ),
        prohibition: tree.joins.prohibition.filter((r) =>
          r.id === id ? ((found = r), false) : true,
        ),
        obligation: tree.joins.obligation.filter((r) =>
          r.id === id ? ((found = r), false) : true,
        ),
      },
      constraints: fromConstraints(tree.constraints),
    };
    return [next, found];
  },

  /** A copy of the tree with the node added at the end of the zone. */
  insert(tree: PolicyTree, zone: Zone, node: RuleNode | ConstraintNode): PolicyTree {
    switch (zone.kind) {
      case "include":
        return { ...tree, include: [...tree.include, node as RefNode] };
      case "joins":
        return {
          ...tree,
          joins: { ...tree.joins, [zone.list]: [...tree.joins[zone.list], node as RefNode] },
        };
      case "lane":
        return {
          ...tree,
          [zone.list]: [...tree[zone.list], PolicyTreeOps.laneItem(zone.action, node)],
        };
      case "constraints": {
        const c = node as ConstraintNode;
        if (!zone.owner) return { ...tree, constraints: [...tree.constraints, c] };
        return PolicyTreeOps.update(tree, zone.owner, (owner) =>
          owner.type === "rule"
            ? { ...owner, constraints: [...owner.constraints, c] }
            : owner.type === "logical"
              ? { ...owner, children: [...owner.children, c] }
              : owner,
        );
      }
    }
  },

  /** What a lane keeps of a node: in one with an action, a condition alone is a rule of its own. */
  laneItem(action: string | undefined, node: RuleNode | ConstraintNode): RuleItem {
    if (!action) return node as RuleItem;
    return node.type === "rule"
      ? { ...node, action }
      : { id: nextId(), type: "rule", action, constraints: [node] };
  },

  /** A copy of the tree with the node `id` replaced by what `change` makes of it. */
  update<T extends RuleNode | ConstraintNode>(
    tree: PolicyTree,
    id: string,
    change: (node: T) => RuleNode | ConstraintNode,
  ): PolicyTree {
    const inConstraints = (list: ConstraintNode[]): ConstraintNode[] =>
      list.map((c) => {
        const own = c.id === id ? (change(c as T) as ConstraintNode) : c;
        return own.type === "logical" ? { ...own, children: inConstraints(own.children) } : own;
      });
    const inRules = (list: RuleItem[]): RuleItem[] =>
      list.map((r) => {
        const own = r.id === id ? (change(r as T) as RuleItem) : r;
        return own.type === "rule" ? { ...own, constraints: inConstraints(own.constraints) } : own;
      });
    const inRefs = (list: RefNode[]): RefNode[] =>
      list.map((r) => (r.id === id ? (change(r as T) as RefNode) : r));
    return {
      ...(tree.extra && { extra: tree.extra }),
      include: inRefs(tree.include),
      permission: inRules(tree.permission),
      prohibition: inRules(tree.prohibition),
      obligation: inRules(tree.obligation),
      joins: {
        permission: inRefs(tree.joins.permission),
        prohibition: inRefs(tree.joins.prohibition),
        obligation: inRefs(tree.joins.obligation),
      },
      constraints: inConstraints(tree.constraints),
    };
  },

  /** Every library piece on the canvas. */
  refs(tree: PolicyTree): RefNode[] {
    const out: RefNode[] = [];
    const fromConstraints = (list: ConstraintNode[]) =>
      list.forEach((c) =>
        c.type === "ref" ? out.push(c) : c.type === "logical" && fromConstraints(c.children),
      );
    out.push(...tree.include);
    for (const l of LISTS) {
      tree[l].forEach((r) => (r.type === "ref" ? out.push(r) : fromConstraints(r.constraints)));
      out.push(...tree.joins[l]);
    }
    fromConstraints(tree.constraints);
    return out;
  },

  /** What still needs filling: empty rules, conditions, claims and parameter values. */
  problems(tree: PolicyTree, mode: BuilderMode, vocabulary?: PolicyVocabulary): string[] {
    const out: string[] = [];
    const rules = LISTS.flatMap((l) => tree[l]);
    const hasExtra = Boolean(tree.extra && Object.keys(tree.extra).length > 0);
    if (mode === "constraint") {
      if (tree.constraints.length !== 1)
        out.push("A constraint template holds exactly one condition.");
      if (tree.constraints.some((c) => c.type === "claim"))
        out.push("A constraint template cannot hold a credential claim.");
    }
    if (mode === "rule" && (rules.length !== 1 || rules[0].type !== "rule"))
      out.push("A rule template holds exactly one rule you write.");
    if (mode === "clauses" && tree.constraints.length + rules.length === 0 && !hasExtra)
      out.push("Drop a condition, a prohibition or a commitment on the canvas.");
    if ((mode === "policy" || mode === "offer") && rules.length + tree.include.length === 0)
      out.push("Drop a rule or a policy on the canvas.");
    if (rules.some((r) => r.type === "rule" && !r.action)) out.push("Every rule needs an action.");
    if (vocabulary) {
      for (const r of tree.obligation) {
        if (
          r.type === "rule" &&
          r.action &&
          !PolicyTreeOps.hasDeclarative({ ...r, commitment: false }, vocabulary)
        ) {
          out.push("An obligation needs a commitment term (marked Not checked).");
        }
      }
    }
    const checkPlaceholder = (val: string) => {
      if (!val.startsWith("$")) return;
      if (!PolicyTreeOps.authoring(mode)) {
        out.push(`Replace placeholder ${val} with a value.`);
      } else if (!/^\$[A-Za-z][\w-]*$/.test(val)) {
        out.push(`Invalid parameter name "${val}" (use $letters_and_digits).`);
      }
    };
    const walk = (list: ConstraintNode[], inGroup = false) =>
      list.forEach((c) => {
        if (c.type === "atomic") {
          if (!c.leftOperand || !c.operator || !c.rightOperand) {
            out.push("Complete or remove the empty conditions.");
          } else {
            checkPlaceholder(c.rightOperand);
          }
        }
        if (c.type === "claim") {
          if (inGroup) out.push("Credential claims go directly on a rule, not inside a group.");
          const path = c.path.trim();
          if (!c.credentialType.trim() || !path || !c.operator || !c.rightOperand.trim()) {
            out.push("Complete or remove the empty conditions.");
          } else {
            checkPlaceholder(c.credentialType.trim());
            if (!path.startsWith("$.") && !path.startsWith("$[") && path !== "$") {
              if (path.startsWith("$")) checkPlaceholder(path);
              else
                out.push(
                  "A claim path is a JSONPath starting with $., e.g. $.credentialSubject.id.",
                );
            }
            checkPlaceholder(c.rightOperand.trim());
          }
        }
        if (c.type === "logical") {
          if (c.children.length === 0) out.push(`An empty "${c.op}" group needs conditions.`);
          walk(c.children, true);
        }
      });
    rules.forEach((r) => r.type === "rule" && walk(r.constraints));
    walk(tree.constraints);
    for (const r of PolicyTreeOps.refs(tree)) {
      if (!r.template) {
        out.push(`${r.reference} is not in the library you see.`);
        continue;
      }
      const pending = PolicyTemplateApi.missing(r.template.parameters, r.values).filter(
        (p) => !(p in r.exposed),
      );
      if (pending.length)
        out.push(
          `${PolicyTemplateApi.title(r.template)}: fill in ${pending.map((p) => p.slice(1)).join(", ")}.`,
        );
    }
    return [...new Set(out)];
  },

  /** Serializes a credential claim; template content escapes a JSONPath `$` as `$$`. */
  writeClaim(c: ClaimNode, escapePath = false): Json {
    const rawPath = c.path.trim();
    const isJsonPath = rawPath.startsWith("$.") || rawPath.startsWith("$[") || rawPath === "$";
    return {
      [OVC_LEFT_OPERAND]: escapePath && isJsonPath ? `$${rawPath}` : rawPath,
      [OVC_SUBJECT_TYPE]: c.credentialType.trim(),
      operator: c.operator,
      rightOperand: PolicyTreeOps.operand(c.rightOperand.trim()),
    };
  },

  /** Reads one `ovc:constraint` object into a `ClaimNode`; `undefined` if malformed. */
  readClaim(written: unknown): ClaimNode | undefined {
    if (!written || typeof written !== "object" || Array.isArray(written)) return undefined;
    const obj = written as Json;
    let path: string | undefined;
    let credentialType: string | undefined;
    let operator: string | undefined;
    let rightRaw: unknown;
    for (const [predicate, value] of Object.entries(obj)) {
      if (predicate.startsWith("@")) continue;
      switch (PolicyVocabulary.key(predicate)) {
        case "ovc:leftOperand": {
          const raw = PolicyTreeOps.text(value);
          path = raw?.startsWith("$$") ? raw.slice(1) : raw;
          break;
        }
        case "ovc:credentialSubjectType":
          credentialType = PolicyTreeOps.text(value);
          break;
        case "odrl:operator": {
          const opText = PolicyTreeOps.text(value);
          operator = opText ? PolicyVocabulary.value(PolicyVocabulary.key(opText)) : undefined;
          break;
        }
        case "odrl:rightOperand":
          rightRaw = value;
          break;
        default:
          return undefined;
      }
    }
    if (!path || !credentialType || !operator || rightRaw === undefined) return undefined;
    const scalar = !Array.isArray(rightRaw) ? PolicyTreeOps.text(rightRaw) : undefined;
    const rightOperand =
      typeof rightRaw === "string"
        ? rightRaw
        : scalar !== undefined
          ? scalar
          : JSON.stringify(rightRaw);
    return {
      id: nextId(),
      type: "claim",
      credentialType,
      path,
      operator,
      rightOperand,
    };
  },

  /** Template content: references with their values, exposed ones bound to `$name`. */
  content(tree: PolicyTree, mode: BuilderMode): unknown {
    const authoring = PolicyTreeOps.authoring(mode);
    const ref = (r: RefNode): Json => {
      const withValues: Json = { ...PolicyTemplateApi.given(r.values) };
      for (const [child, parent] of Object.entries(r.exposed)) withValues[child] = `$${parent}`;
      return Object.keys(withValues).length
        ? { "@ref": r.reference, with: withValues }
        : { "@ref": r.reference };
    };
    const constraint = (c: ConstraintNode): Json =>
      c.type === "ref"
        ? ref(c)
        : c.type === "claim"
          ? PolicyTreeOps.writeClaim(c, authoring)
          : c.type === "atomic"
            ? {
                leftOperand: c.leftOperand,
                operator: c.operator,
                rightOperand: PolicyTreeOps.operand(c.rightOperand),
              }
            : { [c.op]: c.children.map(constraint) };
    const rule = (r: RuleItem): Json => {
      if (r.type === "ref") return ref(r);
      const std = r.constraints.filter((c) => c.type !== "claim").map(constraint);
      const claims = r.constraints
        .filter((c): c is ClaimNode => c.type === "claim")
        .map((c) => PolicyTreeOps.writeClaim(c, authoring));
      return {
        ...(r.extra ?? {}),
        action: r.action,
        ...(std.length > 0 && { constraint: std }),
        ...(claims.length > 0 && { [OVC_CONSTRAINT]: claims }),
      };
    };
    if (mode === "constraint") return tree.constraints[0] ? constraint(tree.constraints[0]) : {};
    if (mode === "rule") {
      const list = LISTS.find((l) => tree[l].length) ?? "permission";
      return tree[list][0] ? { [list]: rule(tree[list][0]) } : {};
    }
    const out: Json = {};
    // Clauses have no permission of their own: one carries their conditions to the agent and back.
    if (mode === "clauses") {
      const std = tree.constraints.filter((c) => c.type !== "claim").map(constraint);
      const claims = tree.constraints
        .filter((c): c is ClaimNode => c.type === "claim")
        .map((c) => PolicyTreeOps.writeClaim(c));
      out.permission = [
        {
          ...(tree.extra ?? {}),
          action: "use",
          constraint: std,
          ...(claims.length > 0 && { [OVC_CONSTRAINT]: claims }),
        },
      ];
    } else if (tree.extra) {
      Object.assign(out, tree.extra);
    }
    if (tree.include.length) out["@include"] = tree.include.map(ref);
    for (const l of LISTS) if (tree[l].length) out[l] = tree[l].map(rule);
    return out;
  },

  /** The value typed in a condition: a JSON list when it is one, else the text. */
  operand(text: string): unknown {
    if (!text.trim().startsWith("[")) return text;
    try {
      return JSON.parse(text);
    } catch {
      return text;
    }
  },

  /** A policy's parts: the canvas as one policy, then each constraint joining a list. */
  parts(tree: PolicyTree, mode: PolicyMode = "offer"): PolicyPart[] {
    const joins = LISTS.flatMap((list) =>
      tree.joins[list].map((r): PolicyPart => ({
        "@ref": r.reference,
        with: PolicyTemplateApi.given(r.values),
        into: list,
      })),
    );
    return [PolicyTreeOps.content(tree, mode) as PolicyPart, ...joins];
  },

  /** Parameters of the template being written: exposed piece parameters and `$name` placeholders. */
  parameters(
    tree: PolicyTree,
    overrides?: Record<string, PolicyTemplateParameterDefinition>,
  ): Record<string, PolicyTemplateParameterDefinition> {
    const out: Record<string, PolicyTemplateParameterDefinition> = {};
    const recordParam = (val: string) => {
      if (/^\$[A-Za-z][\w-]*$/.test(val)) {
        out[val] ??= overrides?.[val] ?? { dataType: "string" };
      }
    };
    const walk = (list: ConstraintNode[]) =>
      list.forEach((c) => {
        if (c.type === "atomic") recordParam(c.rightOperand);
        if (c.type === "claim") {
          recordParam(c.credentialType.trim());
          recordParam(c.path.trim());
          recordParam(c.rightOperand.trim());
        }
        if (c.type === "logical") walk(c.children);
      });
    LISTS.forEach((l) => tree[l].forEach((r) => r.type === "rule" && walk(r.constraints)));
    walk(tree.constraints);
    for (const r of PolicyTreeOps.refs(tree)) {
      for (const [child, parent] of Object.entries(r.exposed)) {
        const def = r.template?.parameters[child];
        if (!def || !parent.trim()) continue;
        const key = `$${parent}`;
        const custom = overrides?.[key];
        const current = r.values[child];
        out[key] = custom
          ? { ...def, ...custom }
          : {
              ...def,
              ...(current !== undefined && current !== "" && { defaultValue: current }),
            };
      }
    }
    return out;
  },

  /** The library piece a plain condition says the same as, with its value; none when no piece does. */
  recognise(constraint: unknown, templates: PolicyTemplateDto[]): RefNode | undefined {
    const said = (constraint ?? {}) as Json;
    const key = (term: unknown) => PolicyVocabulary.key(PolicyTreeOps.text(term) ?? "");
    const operator = key(said.operator);
    // `eq` to one value is `isAnyOf` a list of one: the second reading when no piece has `eq`.
    for (const as of operator === "odrl:eq" ? [operator, "odrl:isAnyOf"] : [operator]) {
      for (const template of templates) {
        const piece = (template.content ?? {}) as Json;
        if (PolicyTreeOps.kind(template) !== "constraint" || !piece.leftOperand) continue;
        if (key(piece.leftOperand) !== key(said.leftOperand) || key(piece.operator) !== as)
          continue;
        const name = String(piece.rightOperand);
        const asked = template.parameters[name];
        const value = asked && PolicyTreeOps.valueOf(asked, said.rightOperand);
        if (value === undefined) continue;
        const node = PolicyTreeOps.ref(template);
        return { ...node, values: { ...node.values, [name]: value } };
      }
    }
    return undefined;
  },

  /** A right operand as the value of a parameter; none when it is not of its type. */
  valueOf(
    parameter: PolicyTemplateParameterDefinition,
    operand: unknown,
  ): ParameterValues[string] | undefined {
    const texts = (Array.isArray(operand) ? operand : [operand]).map(PolicyTreeOps.text);
    if (texts.length === 0 || texts.some((t) => !t)) return undefined;
    if (parameter.dataType === "list") return texts as string[];
    if (texts.length > 1) return undefined;
    if (parameter.dataType === "integer" || parameter.dataType === "float") {
      const number = Number(texts[0]);
      return Number.isNaN(number) ? undefined : number;
    }
    return parameter.dataType === "boolean" ? texts[0] === "true" : texts[0];
  },

  /** The text of a term, alone or under `@id` or `@value`. */
  text(term: unknown): string | undefined {
    const plain =
      term && typeof term === "object" && !Array.isArray(term)
        ? ((term as Json)["@id"] ?? (term as Json)["@value"])
        : term;
    return ["string", "number", "boolean"].includes(typeof plain) ? String(plain) : undefined;
  },

  /** Extracts `ClauseRules` from the ODRL composed for clauses, keeping obligations and packages. */
  clausesOf(odrl: unknown): ClauseRules {
    const doc = (odrl ?? {}) as Json;
    const carrier = (Array.isArray(doc.permission) ? doc.permission[0] : undefined) as
      Json | undefined;
    const out: ClauseRules = {};
    if (Array.isArray(carrier?.constraint) && carrier.constraint.length > 0) {
      out.constraint = carrier.constraint as ClauseRules["constraint"];
    }
    for (const [k, v] of Object.entries(carrier ?? {})) {
      if (k === "action" || k === "constraint") continue;
      if (Array.isArray(v) ? v.length > 0 : v !== undefined) out[k] = v;
    }
    if (Array.isArray(doc.prohibition) && doc.prohibition.length > 0) {
      out.prohibition = doc.prohibition as ClauseRules["prohibition"];
    }
    if (Array.isArray(doc.obligation) && doc.obligation.length > 0) {
      out.obligation = doc.obligation as ClauseRules["obligation"];
    }
    const knownTop = [
      "@context",
      "@id",
      "@type",
      "profile",
      "target",
      "description",
      "permission",
      "prohibition",
      "obligation",
    ];
    for (const [k, v] of Object.entries(doc)) {
      if (!knownTop.includes(k) && v !== undefined) out[k] = v;
    }
    return out;
  },

  /** Reads stored `ClauseRules` onto the canvas, keeping obligations, OVC claims and unknown members. */
  readClauses(clauses: unknown, templates: PolicyTemplateDto[]): PolicyTree {
    const {
      "@context": _ctx,
      constraint,
      prohibition,
      obligation,
      ...rest
    } = (clauses ?? {}) as Json;
    const tree = PolicyTreeOps.parse({ prohibition, obligation }, "clauses", new Map());
    const carrier = PolicyTreeOps.parse(
      {
        permission: [
          {
            action: "use",
            ...(constraint !== undefined && { constraint }),
            ...rest,
          },
        ],
      },
      "offer",
      new Map(),
    ).permission[0] as RuleNode;
    const rawConstraints = asList(constraint) as Json[];
    const head = rawConstraints.map(
      (c, i) => PolicyTreeOps.recognise(c, templates) ?? carrier.constraints[i],
    );
    const tail = carrier.constraints.slice(rawConstraints.length);
    return {
      ...tree,
      constraints: [...head, ...tail],
      ...(carrier.extra && { extra: carrier.extra }),
    };
  },

  /** Parses template or policy content into a `PolicyTree`, preserving unknown rule members. */
  parse(content: unknown, mode: BuilderMode, library: Library): PolicyTree {
    const tree = PolicyTreeOps.empty();
    const ref = (o: Json): RefNode => {
      const reference = String(o["@ref"]);
      const template = library.get(reference);
      const values: ParameterValues = {};
      const exposed: Record<string, string> = {};
      for (const [k, v] of Object.entries((o.with ?? {}) as Json)) {
        if (typeof v === "string" && /^\$[A-Za-z]/.test(v)) exposed[k] = v.slice(1);
        else values[k] = v as ParameterValues[string];
      }
      const defaults = template ? PolicyTemplateApi.defaults(template.parameters) : {};
      return {
        id: nextId(),
        type: "ref",
        reference,
        template,
        values: { ...defaults, ...values },
        exposed,
      };
    };
    const constraint = (c: Json): ConstraintNode => {
      if ("@ref" in c) return ref(c);
      const op = LOGICAL_OPS.find((o) => Array.isArray(c[o]));
      if (op)
        return { id: nextId(), type: "logical", op, children: (c[op] as Json[]).map(constraint) };
      const claim = PolicyTreeOps.readClaim(c);
      if (claim) return claim;
      return {
        id: nextId(),
        type: "atomic",
        leftOperand: String(PolicyTreeOps.text(c.leftOperand) ?? c.leftOperand ?? ""),
        operator: String(PolicyTreeOps.text(c.operator) ?? c.operator ?? "eq"),
        rightOperand:
          typeof c.rightOperand === "string"
            ? c.rightOperand
            : !Array.isArray(c.rightOperand) && PolicyTreeOps.text(c.rightOperand) !== undefined
              ? String(PolicyTreeOps.text(c.rightOperand))
              : JSON.stringify(c.rightOperand ?? ""),
      };
    };
    const rule = (r: Json): RuleItem => {
      if ("@ref" in r) return ref(r);
      const constraints: ConstraintNode[] = (asList(r.constraint) as Json[]).map(constraint);
      const extra: Record<string, unknown> = {};
      for (const [k, v] of Object.entries(r)) {
        if (k === "action" || k === "constraint") continue;
        if (PolicyVocabulary.key(k) === "ovc:constraint") {
          const items = asList(v);
          const claims = items.map(PolicyTreeOps.readClaim);
          if (items.length > 0 && claims.every((c): c is ClaimNode => c !== undefined)) {
            constraints.push(...claims);
            continue;
          }
        }
        extra[k] = v;
      }
      return {
        id: nextId(),
        type: "rule",
        action: String(PolicyTreeOps.text(r.action) ?? r.action ?? ""),
        constraints,
        ...(Object.keys(extra).length > 0 && { extra }),
      };
    };
    const c = (content ?? {}) as Json;
    if (mode === "constraint") {
      if (Object.keys(c).length) tree.constraints = [constraint(c)];
      return tree;
    }
    if (mode === "rule") {
      const list = LISTS.find((l) => l in c);
      if (list) tree[list] = [rule(c[list] as Json)];
      return tree;
    }
    tree.include = ((c["@include"] ?? []) as Json[]).map(ref);
    for (const l of LISTS) tree[l] = (asList(c[l]) as Json[]).map(rule);
    const knownPolicy = ["@include", ...LISTS];
    const extra: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(c)) {
      if (!knownPolicy.includes(k) && v !== undefined) extra[k] = v;
    }
    if (Object.keys(extra).length > 0) tree.extra = extra;
    return tree;
  },
};
