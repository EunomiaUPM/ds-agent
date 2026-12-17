/**
 * Picks an action, operand, right-operand concept or operator among those the agent admits.
 * Unknown terms stay visible and marked so legacy policies show what has to change.
 */

import { cn, formatOperator } from "@eunomia/ui";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@eunomia/ui";
import { PolicyVocabulary, type PolicyTerm } from "shared/src/data/policyVocabulary";

export function PolicyTermSelect({
  terms,
  value,
  onChange,
  placeholder,
  operator = false,
  choice = false,
  className,
  ariaLabel,
  toValue = (t) => t.value,
}: {
  /** Admitted terms; `undefined` while the vocabulary loads. */
  terms: PolicyTerm[] | undefined;
  value: string;
  onChange: (value: string) => void;
  placeholder: string;
  /** Formats operators with their symbol. */
  operator?: boolean;
  /** Formats right-operand choices using their profile label when present. */
  choice?: boolean;
  className?: string;
  ariaLabel?: string;
  /** How the chosen term is written; editors that use full IRIs pass `PolicyVocabulary.iri`. */
  toValue?: (term: PolicyTerm) => string;
}) {
  const known = terms?.find((t) => t.key === PolicyVocabulary.key(value) || t.value === value);
  const unknown = Boolean(value) && terms !== undefined && !known;
  const label = (t: PolicyTerm) =>
    operator
      ? formatOperator(t.value)
      : choice
        ? (t.label ?? t.value)
        : PolicyVocabulary.display(t);

  return (
    <Select
      value={known ? toValue(known) : value}
      onValueChange={onChange}
      disabled={terms === undefined}
    >
      <SelectTrigger
        aria-label={ariaLabel ?? placeholder}
        className={cn(className, unknown && "border-danger-500 text-danger-500")}
        title={
          unknown ? `${value} is not evaluated by this agent: pick another` : known?.description
        }
      >
        <SelectValue placeholder={terms === undefined ? "Loading…" : placeholder} />
      </SelectTrigger>
      <SelectContent>
        {unknown && (
          <SelectItem value={value} disabled>
            {value} (not supported)
          </SelectItem>
        )}
        {(terms ?? []).map((t) => (
          <SelectItem key={t.key} value={toValue(t)} title={t.description}>
            {label(t)}
            {t.declarative && (
              <span className="ml-2 text-2xs text-warn-600 dark:text-warn-400">Not checked</span>
            )}
            {t.kind && <span className="ml-2 text-2xs text-muted-foreground">{t.kind}</span>}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}
