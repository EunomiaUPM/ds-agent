/**
 * governanceDocument.ts
 *
 * The governance form and the ODRL it writes. Negotiating includes seeing, so the form asks who
 * may negotiate and who else may only see the resource; it can never contradict itself.
 */

/** Who a capability is granted to. */
export type Grantee = "everyone" | "listed" | "nobody";

export interface Grant {
  who: Grantee;
  participants: string[];
}

/** Negotiating includes seeing, so the form asks who negotiates and who else only sees it. */
export interface GovernanceForm {
  negotiate: Grant;
  /** Who may see it without negotiating; moot when everyone may negotiate. */
  seeAlso: Grant;
}

const NEGOTIATE = "eunomia:negotiate";
const DISCOVER = "eunomia:discover";

/** The ODRL a governance form writes, and the form an ODRL document reads as, when it can. */
export class GovernanceDocument {
  static readonly OPEN: GovernanceForm = {
    negotiate: { who: "everyone", participants: [] },
    seeAlso: { who: "nobody", participants: [] },
  };

  static write(form: GovernanceForm): Record<string, unknown> {
    const permission = [GovernanceDocument.rule(NEGOTIATE, form.negotiate)];
    if (form.negotiate.who !== "everyone") {
      permission.push(GovernanceDocument.rule(DISCOVER, form.seeAlso));
    }
    return { permission: permission.filter((r) => r !== null) };
  }

  /** None when the document says more than this form can show; it is edited as JSON then. */
  static read(content: unknown): GovernanceForm | null {
    const doc = (content ?? {}) as Record<string, unknown>;
    if (doc.prohibition) return null;
    const rules = (Array.isArray(doc.permission) ? doc.permission : []) as Record<
      string,
      unknown
    >[];
    const form: GovernanceForm = {
      negotiate: { who: "nobody", participants: [] },
      seeAlso: { who: "nobody", participants: [] },
    };
    const seen = new Set<string>();
    for (const rule of rules) {
      const action = [NEGOTIATE, DISCOVER].find((a) => GovernanceDocument.same(rule.action, a));
      if (!action || seen.has(action)) return null;
      seen.add(action);
      const grant = GovernanceDocument.grant(rule);
      if (!grant) return null;
      if (action === NEGOTIATE) form.negotiate = grant;
      else form.seeAlso = grant;
    }
    return form;
  }

  /** What the form grants, in one sentence. */
  static summary(form: GovernanceForm): string {
    const who = (g: Grant) =>
      g.participants.length === 1 ? g.participants[0] : `${g.participants.length} participants`;
    const negotiate = form.negotiate;
    if (negotiate.who === "everyone") return "Every participant sees it and may negotiate it.";
    const negotiators =
      negotiate.who === "nobody" || negotiate.participants.length === 0
        ? "Nobody may negotiate it"
        : `${who(negotiate)} may negotiate it`;
    const see = form.seeAlso;
    if (see.who === "everyone") return `${negotiators}; every other participant only sees it.`;
    if (see.who === "listed" && see.participants.length > 0) {
      return `${negotiators}; ${who(see)} only see it; to anyone else it does not exist.`;
    }
    return `${negotiators}; to anyone else it does not exist.`;
  }

  private static rule(action: string, grant: Grant): Record<string, unknown> | null {
    if (grant.who === "nobody") return null;
    if (grant.who === "everyone") return { action };
    if (grant.participants.length === 0) return null;
    return {
      action,
      constraint: [
        {
          leftOperand: "eunomia:participant",
          operator: "isAnyOf",
          rightOperand: grant.participants.map((id) => ({ "@id": id })),
        },
      ],
    };
  }

  private static grant(rule: Record<string, unknown>): Grant | null {
    const constraints = (Array.isArray(rule.constraint) ? rule.constraint : []) as Record<
      string,
      unknown
    >[];
    if (constraints.length === 0) return { who: "everyone", participants: [] };
    const ids = GovernanceDocument.participants(constraints);
    return ids ? { who: "listed", participants: ids } : null;
  }

  private static same(action: unknown, key: string): boolean {
    const name = key.split(":")[1];
    return action === key || (typeof action === "string" && action.endsWith(`/${name}`));
  }

  private static participants(constraints: Record<string, unknown>[]): string[] | null {
    if (constraints.length !== 1) return null;
    const [c] = constraints;
    if (!String(c.leftOperand ?? "").endsWith("participant")) return null;
    const values = Array.isArray(c.rightOperand) ? c.rightOperand : [c.rightOperand];
    const ids = values.map((v) =>
      typeof v === "string" ? v : ((v as Record<string, unknown>)?.["@id"] as string | undefined),
    );
    return ids.every((id): id is string => !!id) ? ids : null;
  }
}
