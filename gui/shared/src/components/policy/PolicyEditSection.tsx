/**
 * PolicyEditSection.tsx
 *
 * Accordion section for editing ODRL policy rules inline.
 * Provides full CRUD functionality for permissions, prohibitions, and obligations.
 *
 * Unlike PolicyTemplateSection (for template-based editing), this component
 * allows direct editing of policy content with selects and inputs.
 *
 * @example
 * <PolicyEditSection
 *   type="permission"
 *   items={policy.permission}
 *   onAdd={(type) => addComponent(type)}
 *   onRemove={(type, idx) => removeComponent(type, idx)}
 *   onActionChange={(type, idx, value) => updateAction(type, idx, value)}
 *   onAddConstraint={(type, idx) => addConstraint(type, idx)}
 *   onRemoveConstraint={(type, idx, cIdx) => removeConstraint(type, idx, cIdx)}
 *   onOperandChange={(type, idx, cIdx, operand, value) => updateOperand(...)}
 * />
 */

import React from "react";
import { Accordion, AccordionContent, AccordionItem, AccordionTrigger } from "@eunomia/ui";
import { Button } from "@eunomia/ui";
import { Plus, Trash } from "lucide-react";
import { Input } from "@eunomia/ui";
import { PolicyVocabulary, usePolicyVocabulary } from "shared/src/data/policyVocabulary";
import { PolicyTermSelect } from "./PolicyTermSelect";

// =============================================================================
// TYPES
// =============================================================================

/** Policy component type identifier */
export type ComponentType = "permission" | "obligation" | "prohibition";

/** Constraint operand field identifier */
export type OperandType = "leftOperand" | "rightOperand" | "operator";

/**
 * Props for the PolicyEditSection component.
 */
export interface PolicyEditSectionProps {
  /** Type of policy section to render */
  type: ComponentType;

  /** List of policy items (permissions, obligations, or prohibitions) */
  items: any[];

  /** Callback when a new policy item is added */
  onAdd: (type: ComponentType) => void;

  /** Callback when a policy item is removed */
  onRemove: (type: ComponentType, index: number) => void;

  /** Callback when a policy item's action changes */
  onActionChange: (type: ComponentType, index: number, value: string) => void;

  /** Callback when a constraint is added to a policy item */
  onAddConstraint: (type: ComponentType, index: number) => void;

  /** Callback when a constraint is removed from a policy item */
  onRemoveConstraint: (type: ComponentType, index: number, constraintIndex: number) => void;

  /** Callback when a constraint's operand value changes */
  onOperandChange: (
    type: ComponentType,
    index: number,
    constraintIndex: number,
    operand: OperandType,
    value: string,
  ) => void;
}

// =============================================================================
// STYLES
// =============================================================================

/**
 * Color-coded styles for each policy type.
 */
const SECTION_STYLES = {
  permission: {
    accordionItem: "bg-success-500/10 border border-success-600/20",
    trigger: "bg-success-400/25",
    removeIcon: "text-foreground",
  },
  obligation: {
    accordionItem: "bg-warn-500/10 border border-warn-600/20",
    trigger: "bg-warn-400/25",
    removeIcon: "text-danger",
  },
  prohibition: {
    accordionItem: "bg-danger-500/10 border border-danger-600/20",
    trigger: "bg-danger-500/25",
    removeIcon: "text-foreground",
  },
} as const;

// =============================================================================
// COMPONENT
// =============================================================================

/**
 * Full-featured policy section editor.
 *
 * Provides:
 * - Add/remove policy items
 * - Action selection from ODRL actions
 * - Constraint management with operand selectors
 *
 * @param props - PolicyEditSection properties
 * @returns A collapsible section with inline policy editing
 */
export const PolicyEditSection: React.FC<PolicyEditSectionProps> = ({
  type,
  items,
  onAdd,
  onRemove,
  onActionChange,
  onAddConstraint,
  onRemoveConstraint,
  onOperandChange,
}) => {
  const vocabulary = usePolicyVocabulary();
  const currentStyle = SECTION_STYLES[type];

  return (
    <Accordion type="single" collapsible className="w-full">
      <AccordionItem value="item-1" className={currentStyle.accordionItem}>
        {/* Section Header */}
        <AccordionTrigger
          className={`text-foreground-300 flex ${currentStyle.trigger} uppercase overflow-hidden rounded-md data-[state=open]:rounded-b-none`}
        >
          <div className="flex items-center w-full">
            <p className="text-current">{type}</p>
          </div>
        </AccordionTrigger>

        {/* Section Content */}
        <AccordionContent className="relative">
          {/* Add new item button */}
          <Button
            type="button"
            className="border-b border-line"
            variant="outline"
            size="xs"
            onClick={() => onAdd(type)}
          >
            <Plus />
            Add {type}
          </Button>

          {/* Policy items list */}
          {items.map((item, i) => (
            <div key={`${type}-${i}-${item.action || "new"}`}>
              <div className="policy-item-create">
                {/* Item header with action label and remove button */}
                <div className="flex justify-between">
                  <p className="mb-2">Action:</p>
                  <Button
                    type="button"
                    variant="icon_destructive"
                    size="xs"
                    className="ml-4 border"
                    onClick={() => onRemove(type, i)}
                  >
                    <Trash className={`mb-0.5 ${currentStyle.removeIcon}`} />
                    Remove {type}
                  </Button>
                </div>

                {/* Action selector */}
                <PolicyTermSelect
                  terms={vocabulary?.actionsFor(type === "permission" ? "offer" : "commitment")}
                  value={item.action}
                  onChange={(value: string) => onActionChange(type, i, value)}
                  placeholder="Select action"
                  className="w-[240px]"
                />

                {/* Constraints section */}
                <div className="h-6" />
                <p className="mb-2">Constraints:</p>

                {/* Constraint list */}
                {item.constraint?.map((constraint: any, j: number) => (
                  <div className="flex flex-col gap-2" key={j}>
                    <div className="constraint-create flex gap-3 items-end">
                      {/* Left operand selector */}
                      <div className="flex flex-col">
                        <p className="text-xs text-gray-700 dark:text-muted-foreground mb-1">
                          Left Operand:
                        </p>
                        <PolicyTermSelect
                          terms={vocabulary?.leftOperandsFor(
                            type === "permission" ? "decided" : "commitment",
                          )}
                          value={constraint.leftOperand}
                          onChange={(value: string) =>
                            onOperandChange(type, i, j, "leftOperand", value)
                          }
                          placeholder="Select item"
                          className="w-[200px] font-mono"
                        />
                      </div>

                      {/* Operator selector */}
                      <div className="flex flex-col">
                        <p className="text-xs text-gray-700 dark:text-muted-foreground mb-1">
                          Operator:
                        </p>
                        <PolicyTermSelect
                          terms={vocabulary?.operatorsFor(constraint.leftOperand ?? "")}
                          value={constraint.operator}
                          onChange={(value: string) =>
                            onOperandChange(type, i, j, "operator", value)
                          }
                          placeholder="Select operator"
                          operator
                          className="w-[140px]"
                        />
                      </div>

                      {/* Right operand input */}
                      <div className="flex flex-col">
                        <p className="text-xs text-gray-700 dark:text-muted-foreground mb-1">
                          Right Operand:
                        </p>
                        <Input
                          placeholder={PolicyVocabulary.placeholder(
                            vocabulary?.leftOperand(constraint.leftOperand ?? "")?.kind,
                          )}
                          value={constraint.rightOperand}
                          onChange={(ev) =>
                            onOperandChange(type, i, j, "rightOperand", ev.currentTarget.value)
                          }
                        />
                      </div>

                      {/* Remove constraint button */}
                      <div>
                        <Button
                          type="button"
                          variant="icon_destructive"
                          size="icon"
                          onClick={() => onRemoveConstraint(type, i, j)}
                        >
                          <Trash className="mb-0.5" />
                        </Button>
                      </div>
                    </div>
                  </div>
                ))}

                {/* Add constraint button */}
                <Button
                  type="button"
                  size="xs"
                  variant="outline"
                  className="mt-3"
                  onClick={() => onAddConstraint(type, i)}
                >
                  <Plus />
                  Add constraint
                </Button>
              </div>
            </div>
          ))}
        </AccordionContent>
      </AccordionItem>
    </Accordion>
  );
};
