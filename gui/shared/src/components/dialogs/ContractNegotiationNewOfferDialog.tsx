/**
 * ContractNegotiationOfferDialog.tsx
 *
 * Dialog for making a counter-offer in a contract negotiation.
 * Allows provider to modify policy terms via PolicyWrapperEdit.
 *
 * @example
 * <ContractNegotiationOfferDialog process={cnProcess} />
 */

import { useState } from "react";
import { useRpcSetupOfferInit } from "shared/src/data/orval/negotiation-rp-c/negotiation-rp-c";
import { EUNOMIA_CONTEXT } from "shared/src/data/eunomia";
import { BaseProcessDialog } from "./base";
import { urnInfoItem } from "./base/infoItemMappers";
import { encodePathId, Heading } from "@eunomia/ui";
import { useGetGovernanceGrants } from "shared/src/data/orval/governance/governance";
import { useNavigate } from "@tanstack/react-router";
import { PolicyWrapperShow } from "../PolicyWrapperShow";
import { InfoItemProps } from "@eunomia/ui";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@eunomia/ui";
import { useGetAllParticipants } from "../../data/orval/participants/participants";
import { OdrlPolicyDto, ParticipantDto } from "../../data/orval/model";
import { useMyWellKnownDSPPath, useParticipantDSPPath } from "../../hooks/useWellKnownUrl";

// =============================================================================
// TYPES
// =============================================================================

/**
 * Props for the ContractNegotiationOfferDialog component.
 */
export interface ContractNegotiationNewOfferDialogProps {
  /** The ODRL policy to negotiate */
  policy: OdrlPolicyDto;

  /** ID of the parent catalog */
  catalogId: string;

  /** ID of the dataset */
  datasetId: string;

  /** Callback when the dialog is closed */
  onClose?: () => void;
}

// =============================================================================
// COMPONENT
// =============================================================================

/**
 * Dialog for making a contract negotiation counter-offer.
 *
 * Features:
 * - Displays current CN process information
 * - Allows policy modification via PolicyWrapperEdit
 * - Submits counter-offer to consumer
 */
export const ContractNegotiationNewOfferDialog = ({
  policy,
  catalogId,
  datasetId,
  onClose,
}: ContractNegotiationNewOfferDialogProps) => {
  // ---------------------------------------------------------------------------
  // State & Hooks
  // ---------------------------------------------------------------------------

  const navigate = useNavigate();
  const { mutateAsync: setupOffer } = useRpcSetupOfferInit();
  const { data: participants, refetch: refetchParticipants } = useGetAllParticipants();
  const [selectedParticipant, setSelectedParticipant] = useState<ParticipantDto | null>(null);
  const peerId = selectedParticipant?.participant_id ?? "";
  // Governance must grant the peer negotiation over the dataset, or the offer is refused.
  const { data: grants } = useGetGovernanceGrants(datasetId, encodePathId(peerId), {
    query: { enabled: !!peerId },
  });
  const notGranted =
    grants?.status === 200 && !grants.data.capabilities.includes("negotiate")
      ? grants.data.reasons
      : null;
  const myDspPath = useMyWellKnownDSPPath();
  const { resolve: resolveProviderDspPath } = useParticipantDSPPath(undefined);

  // ---------------------------------------------------------------------------
  // Info Items
  // ---------------------------------------------------------------------------

  const infoItems: InfoItemProps[] = [
    urnInfoItem("Catalog ID", catalogId),
    urnInfoItem("Dataset ID", datasetId),
  ].filter((item): item is InfoItemProps => item !== undefined);

  // ---------------------------------------------------------------------------
  // Submit Handler
  // ---------------------------------------------------------------------------

  const handleSubmit = async () => {
    const resolvedPath = selectedParticipant?.participant_id
      ? await resolveProviderDspPath(selectedParticipant.participant_id)
      : null;

    const res = await setupOffer({
      data: {
        "@context": EUNOMIA_CONTEXT,
        "@type": "RpcNegotiationOfferInitMessage",
        associatedAgentPeer: selectedParticipant?.participant_id || "",
        consumerAddress: resolvedPath || "", // Use resolved path
        callbackAddress: myDspPath || "",
        offer: {
          "@id": policy.id,
        },
      },
    });
    if (res.status === 201) {
      onClose?.();
      navigate({
        to: "/contract-negotiation",
      });
    }
  };

  // ---------------------------------------------------------------------------
  // Load Participants
  // ---------------------------------------------------------------------------

  const loadParticipants = async () => {
    await refetchParticipants();
  };

  const handleParticipantChange = (value: string) => {
    if (participants && Array.isArray(participants.data)) {
      const selected = participants.data.find((p) => p.participant_id === value);
      if (selected) {
        setSelectedParticipant(selected);
      }
    }
  };

  // ---------------------------------------------------------------------------
  // After Info Content (Policy show and Participant selector)
  // ---------------------------------------------------------------------------

  const policyContent = (
    <div>
      <div className="pt-4">
        <Heading level="h6" className="mb-2">
          Select an authenticated peer to send the offer to.
        </Heading>
        <Select
          onValueChange={handleParticipantChange}
          value={selectedParticipant?.participant_id}
          onOpenChange={loadParticipants}
        >
          <SelectTrigger>
            <SelectValue placeholder="Select a peer" />
          </SelectTrigger>
          <SelectContent>
            {Array.isArray(participants?.data) &&
              participants.data
                .filter((participant) => participant.participant_id !== "Agent")
                .map((participant) => (
                  <SelectItem
                    key={participant.participant_id}
                    value={participant.participant_id || ""}
                  >
                    {participant.participant_nick || participant.participant_id} -{" "}
                    {participant.base_url}
                  </SelectItem>
                ))}
          </SelectContent>
        </Select>
        {notGranted && (
          <div className="mt-2 rounded-md border border-warn-700 bg-warn-700/20 p-3 text-sm">
            Governance of this dataset does not let this peer negotiate, so the offer would be
            refused. Grant it in the dataset's Governance tab.
            {notGranted.length > 0 && (
              <ul className="mt-1 list-disc pl-5 text-foreground-300">
                {notGranted.map((r) => (
                  <li key={r}>{r}</li>
                ))}
              </ul>
            )}
          </div>
        )}
      </div>

      <div className="pt-4">
        <Heading level="h6" className="mb-2">
          Current offer
        </Heading>
        <PolicyWrapperShow
          policy={policy}
          datasetId={datasetId}
          catalogId={catalogId}
          datasetName=""
        />
      </div>
    </div>
  );

  // ---------------------------------------------------------------------------
  // Render
  // ---------------------------------------------------------------------------

  return (
    <BaseProcessDialog
      title="Contract Negotiation Offer"
      description="Send a Contract Negotiation Offer."
      infoItems={infoItems}
      afterInfoContent={policyContent}
      submitLabel="Send Offer"
      submitVariant="outline"
      onSubmit={handleSubmit}
      scrollable
      disabledSubmit={!selectedParticipant || !!notGranted}
    />
  );
};
