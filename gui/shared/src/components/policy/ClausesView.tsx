import type { ClauseRules } from "shared/src/data/orval/model";
import type { PolicyVocabulary } from "shared/src/data/policyVocabulary";
import { OdrlRulesView } from "./OdrlRulesView";

/** What the clauses of a catalog add to every offer below: conditions, prohibitions, commitments. */
export function ClausesView({
  clauses,
  vocabulary,
}: {
  clauses: ClauseRules;
  vocabulary?: PolicyVocabulary;
}) {
  const {
    "@context": _ctx,
    constraint = [],
    prohibition = [],
    obligation = [],
    ...other
  } = clauses ?? {};
  const permissionRule = { constraint: constraint as unknown, ...other };
  const hasConditions = constraint.length > 0 || OdrlRulesView.claims(permissionRule).length > 0;
  const hasRules = prohibition.length > 0 || obligation.length > 0;

  return (
    <div className="space-y-3">
      {hasConditions && (
        <div className="space-y-1.5">
          <p className="text-xs text-muted-foreground">Every permission also asks for</p>
          <OdrlRulesView.Constraints rule={permissionRule} vocabulary={vocabulary} />
        </div>
      )}
      {hasRules && <OdrlRulesView policy={{ prohibition, obligation }} vocabulary={vocabulary} />}
    </div>
  );
}
