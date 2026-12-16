/**
 * governanceDocument.ts
 *
 * The governance form and the ODRL it writes. Each capability is granted by a list of
 * alternatives, one rule each: meeting any of them is enough.
 */

/** One way to be granted a capability. */
export type Alternative =
  /** Whoever holds every credential in `all` and, if there are some in `any`, one of those. */
  | { kind: "credentials"; all: string[]; any: string[] }
  | { kind: "participants"; participants: string[] }
  | { kind: "everyone" };

/** No alternatives grant it to nobody. */
export interface GovernanceForm {
  see: Alternative[];
  /** Whoever may negotiate also sees the resource. */
  negotiate: Alternative[];
}

const ACTIONS = { see: "eunomia:discover", negotiate: "eunomia:negotiate" } as const;

type Json = Record<string, unknown>;

/** The ODRL a governance form writes, and the form an ODRL document reads as, when it can. */
export class GovernanceDocument {
  static readonly OPEN: GovernanceForm = { see: [], negotiate: [{ kind: "everyone" }] };

  static readonly SECTIONS = ["see", "negotiate"] as const;

  static write(form: GovernanceForm): Json {
    return {
      permission: GovernanceDocument.SECTIONS.flatMap((section) =>
        form[section].map((alternative) => GovernanceDocument.rule(ACTIONS[section], alternative)),
      ),
    };
  }

  /** None when the document says more than this form can show; it is edited as JSON then. */
  static read(content: unknown): GovernanceForm | null {
    const doc = (content ?? {}) as Json;
    if (GovernanceDocument.list(doc.prohibition).length > 0) return null;
    if (GovernanceDocument.list(doc.obligation).length > 0) return null;
    const form: GovernanceForm = { see: [], negotiate: [] };
    for (const rule of GovernanceDocument.list(doc.permission) as Json[]) {
      const section = GovernanceDocument.SECTIONS.find((s) =>
        GovernanceDocument.same(rule.action, ACTIONS[s]),
      );
      const plain = Object.keys(rule).every((k) => ["action", "constraint", "@type"].includes(k));
      const alternative = plain ? GovernanceDocument.alternative(rule) : null;
      if (!section || !alternative) return null;
      form[section].push(alternative);
    }
    return form;
  }

  /** Whether an alternative still names nothing, so it cannot be saved. */
  static incomplete(alternative: Alternative): boolean {
    switch (alternative.kind) {
      case "credentials":
        return alternative.all.length === 0 && alternative.any.length === 0;
      case "participants":
        return alternative.participants.length === 0;
      case "everyone":
        return false;
    }
  }

  /** The credential types a form names, to suggest them again. */
  static credentials(form: GovernanceForm): string[] {
    const named = GovernanceDocument.SECTIONS.flatMap((s) => form[s]).flatMap((a) =>
      a.kind === "credentials" ? [...a.all, ...a.any] : [],
    );
    return [...new Set(named)].sort();
  }

  /** What the form grants, in one or two sentences. */
  static summary(form: GovernanceForm): string {
    const [see, negotiate] = GovernanceDocument.SECTIONS.map((section) =>
      form[section].filter((a) => !GovernanceDocument.incomplete(a)),
    );
    const everyone = (section: Alternative[]) => section.some((a) => a.kind === "everyone");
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

  /** An alternative in words. */
  static describe(alternative: Alternative): string {
    switch (alternative.kind) {
      case "everyone":
        return "every participant";
      case "participants":
        return alternative.participants.length === 1
          ? alternative.participants[0]
          : `${alternative.participants.length} named participants`;
      case "credentials": {
        const all = alternative.all.join(" and ");
        const any = alternative.any.join(" or ");
        if (all && any) {
          return `holders of ${all} and ${alternative.any.length > 1 ? `one of ${any}` : any}`;
        }
        return `holders of ${all || any}`;
      }
    }
  }

  private static who(alternatives: Alternative[]): string {
    return alternatives.map((a) => GovernanceDocument.describe(a)).join(", or ");
  }

  private static rule(action: string, alternative: Alternative): Json {
    switch (alternative.kind) {
      case "everyone":
        return { action };
      case "participants":
        return {
          action,
          constraint: [
            {
              leftOperand: "eunomia:participant",
              operator: "isAnyOf",
              rightOperand: alternative.participants.map((id) => ({ "@id": id })),
            },
          ],
        };
      case "credentials": {
        const constraint: Json[] = alternative.all.map((type) => ({
          leftOperand: "eunomia:credentialType",
          operator: "eq",
          rightOperand: type,
        }));
        if (alternative.any.length > 0) {
          constraint.push({
            leftOperand: "eunomia:credentialType",
            operator: "isAnyOf",
            rightOperand: alternative.any,
          });
        }
        return { action, constraint };
      }
    }
  }

  /** The alternative a rule reads as; none if its conditions are not all of one kind. */
  private static alternative(rule: Json): Alternative | null {
    const constraints = GovernanceDocument.list(rule.constraint) as Json[];
    if (constraints.length === 0) return { kind: "everyone" };
    const about = (operand: string) =>
      constraints.every((c) => GovernanceDocument.same(c.leftOperand, operand));
    if (about("eunomia:participant")) {
      const [only] = constraints;
      const participants = GovernanceDocument.terms(only.rightOperand);
      const listed = ["eq", "isAnyOf"].some((op) =>
        GovernanceDocument.same(only.operator, `odrl:${op}`),
      );
      return constraints.length === 1 && listed && participants
        ? { kind: "participants", participants }
        : null;
    }
    return about("eunomia:credentialType") ? GovernanceDocument.held(constraints) : null;
  }

  private static held(constraints: Json[]): Alternative | null {
    const all: string[] = [];
    let any: string[] = [];
    for (const { operator, rightOperand } of constraints) {
      const types = GovernanceDocument.terms(rightOperand);
      if (!types) return null;
      if (["eq", "isAllOf"].some((op) => GovernanceDocument.same(operator, `odrl:${op}`))) {
        all.push(...types);
      } else if (GovernanceDocument.same(operator, "odrl:isAnyOf") && any.length === 0) {
        any = types;
      } else {
        return null;
      }
    }
    return { kind: "credentials", all, any };
  }

  /** Whether `term` is `key`, written short, prefixed or as an IRI, alone or under `@id`. */
  private static same(term: unknown, key: string): boolean {
    const text = typeof term === "string" ? term : (term as Json | null)?.["@id"];
    const name = key.split(":")[1];
    return typeof text === "string" && (text === name || new RegExp(`[:/#]${name}$`).test(text));
  }

  /** The texts of a right operand; none if any of them is not a plain term. */
  private static terms(value: unknown): string[] | null {
    const texts = GovernanceDocument.list(value).map((v) =>
      typeof v === "string" ? v : (v as Json | null)?.["@id"],
    );
    const plain = texts.length > 0 && texts.every((t) => typeof t === "string" && t !== "");
    return plain ? (texts as string[]) : null;
  }

  /** JSON-LD writes a single value bare, so one and many read the same. */
  private static list(value: unknown): unknown[] {
    if (value === undefined || value === null) return [];
    return Array.isArray(value) ? value : [value];
  }
}
