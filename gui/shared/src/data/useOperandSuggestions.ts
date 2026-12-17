// Known values of a left operand, so a condition offers the participants and credential types the
// agent has already seen instead of a blank field.

import { useMemo } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { GovernanceDocument } from "shared/src/data/governanceDocument";
import { PolicyVocabulary } from "shared/src/data/policyVocabulary";
import { useParticipantDirectory } from "shared/src/data/useParticipantDirectory";

export interface Suggestion {
  value: string;
  label: string;
}

/** The suggestions of a left operand, written in any form; none for one it knows nothing of. */
export function useOperandSuggestions(): (leftOperand?: string) => Suggestion[] {
  const { byId } = useParticipantDirectory();
  const queryClient = useQueryClient();
  const participants = useMemo(
    () =>
      [...byId.values()].map((p) => ({
        value: p.participant_id,
        label: p.participant_nick ?? p.participant_id,
      })),
    [byId],
  );

  return (leftOperand = "") => {
    switch (PolicyVocabulary.key(leftOperand)) {
      case "eunomia:participant":
        return participants;
      case "eunomia:credentialType": {
        const policies = queryClient
          .getQueriesData({
            predicate: ({ queryKey }) =>
              /\/(governance|resource-policies|odrl-policies|clauses)\//.test(String(queryKey[0])),
          })
          .map(([, answer]) => answer);
        return GovernanceDocument.credentialTypes(policies).map((t) => ({ value: t, label: t }));
      }
      default:
        return [];
    }
  };
}
