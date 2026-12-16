import type { ClauseRules } from "shared/src/data/orval/model";
import { OdrlRulesView } from "./OdrlRulesView";

/** What the clauses of a catalog add to an offer: conditions on its permissions, prohibitions. */
export function ClausesView({ clauses }: { clauses: ClauseRules }) {
  const { constraint = [], prohibition = [] } = clauses;
  return (
    <div className="space-y-3">
      {constraint.length > 0 && (
        <div className="space-y-1.5">
          <p className="text-xs text-muted-foreground">Every permission also asks for</p>
          <OdrlRulesView.Constraints rule={{ constraint: constraint as never }} />
        </div>
      )}
      {prohibition.length > 0 && <OdrlRulesView policy={{ prohibition }} />}
    </div>
  );
}
