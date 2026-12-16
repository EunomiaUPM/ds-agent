/**
 * PolicyTermSelect.tsx
 *
 * Picks an action, left operand or operator among those the policy engine evaluates. A term the
 * engine does not know stays visible, marked, so an old policy shows what has to change.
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
  className,
  ariaLabel,
  toValue = (t) => t.value,
}: {
  /** The admitted terms; `undefined` while the vocabulary loads. */
  terms: PolicyTerm[] | undefined;
  value: string;
  onChange: (value: string) => void;
  placeholder: string;
  /** Shows operators with their symbol. */
  operator?: boolean;
  className?: string;
  ariaLabel?: string;
  /** How the chosen term is written; editors that use full IRIs pass `PolicyVocabulary.iri`. */
  toValue?: (term: PolicyTerm) => string;
}) {
  const known = terms?.find((t) => t.key === PolicyVocabulary.key(value));
  const unknown = Boolean(value) && terms !== undefined && !known;
  const label = (t: PolicyTerm) => (operator ? formatOperator(t.value) : t.value);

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
            {t.kind && <span className="ml-2 text-2xs text-muted-foreground">{t.kind}</span>}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}
