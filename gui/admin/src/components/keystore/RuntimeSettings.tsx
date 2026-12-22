import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { Badge, Button, Checkbox, Input, Label, Textarea } from "@eunomia/ui";
import {
  Building2,
  KeyRound,
  Plus,
  RotateCcw,
  Save,
  ShieldCheck,
  Waypoints,
  X,
} from "lucide-react";
import { customInstance } from "shared/src/data/orval-mutator";
import { conflictToast, isConflict } from "shared/src/lib/conflict";

/** A credential asked for: a type, any one of several, or `one_of` options (each needs all its types). */
type VcRequirement = string | string[] | { one_of: (string | string[])[] };

type Address = {
  country_code: string;
  country_name?: string | null;
  locality?: string | null;
  postal_code?: string | null;
  street_address?: string | null;
};

type LegalPerson = {
  name: string;
  description?: string | null;
  legal_address: Address;
  headquarters_address: Address;
};

/** What changes at runtime in the monolith, as the form edits it. */
type AgentLive = {
  vcs_requested: VcRequirement[];
  class_id: string;
  legal_person: LegalPerson | null;
  proxy_max_retries: number;
  policy_cache_ttl_secs?: number;
};

/** What `GET /keystore/live/{section}` answers: the section in use and, once saved, its version. */
type SectionView<T> = { value: T; version: number | null };

/** The editable sections the monolith serves; `legal_person` only with Gaia-X. */
type LiveSections = {
  client: SectionView<{ class_id: string; display?: string | null }>;
  requested_vcs: SectionView<{ vcs_requested: VcRequirement[] }>;
  proxy: SectionView<
    { max_retries: number; policy_cache_ttl_secs?: number } & Record<string, unknown>
  >;
  legal_person?: SectionView<LegalPerson>;
};

const URL = "/v1/keystore/live";

/** Every section, each from `{api}/keystore/live/{section}`; `null` if the agent does not serve them. */
const fetchSections = async (): Promise<LiveSections | null> => {
  const names = await customInstance<{ status: number; data: string[] }>(URL);
  if (names.status !== 200) return null;
  const entries = await Promise.all(
    names.data.map(async (name) => {
      const res = await customInstance<{ status: number; data: SectionView<unknown> }>(
        `${URL}/${name}`,
      );
      return [name, res.data] as const;
    }),
  );
  return Object.fromEntries(entries) as unknown as LiveSections;
};

/** The sections as the form shows them. */
const toForm = (sections: LiveSections): AgentLive => ({
  vcs_requested: sections.requested_vcs.value.vcs_requested,
  class_id: sections.client.value.class_id,
  legal_person: sections.legal_person?.value ?? null,
  proxy_max_retries: sections.proxy.value.max_retries,
  policy_cache_ttl_secs: sections.proxy.value.policy_cache_ttl_secs,
});

/** The form back as sections, keeping what it does not edit. */
const fromForm = (draft: AgentLive, sections: LiveSections): Record<string, unknown> => ({
  client: { ...sections.client.value, class_id: draft.class_id },
  requested_vcs: { ...sections.requested_vcs.value, vcs_requested: draft.vcs_requested },
  proxy: {
    ...sections.proxy.value,
    max_retries: draft.proxy_max_retries,
    policy_cache_ttl_secs: draft.policy_cache_ttl_secs,
  },
  ...(sections.legal_person && draft.legal_person ? { legal_person: draft.legal_person } : {}),
});

/** Types the agents know, offered while typing. */
const KNOWN_TYPES = [
  "DataSpaceParticipant",
  "DataSpacePremium",
  "gx:LegalPerson",
  "gx:Issuer",
  "gx:VatID",
  "gx:LeiCode",
  "gx:TaxID",
  "gx:EORI",
  "gx:EUID",
  "gx:LocalRegistrationNumber",
  "gx:CountryCompanyNumber",
  "gx:LabelCredential",
  "gx:ParticipantComplianceCredential",
];

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

const LIVE_QUERY_KEY = ["keystore-live"];

/** The settings that change without a restart (`{api}/keystore/live`), as a form. */
export const RuntimeSettings = () => {
  const queryClient = useQueryClient();
  // `null` when the agent does not serve them (no root, or no keystore).
  const { data: sections = null, refetch } = useQuery({
    queryKey: LIVE_QUERY_KEY,
    queryFn: fetchSections,
    retry: false,
  });
  const view = sections && { value: toForm(sections) };
  // The newest saved section's version; `0` while all are the config file's.
  const savedVersion = Math.max(
    0,
    ...Object.values(sections ?? {}).map((section) => section?.version ?? 0),
  );
  // The user's edits; `null` while the form shows what is saved.
  const [edits, setDraft] = useState<AgentLive | null>(null);
  const draft = edits ?? view?.value ?? null;
  const [isSaving, setIsSaving] = useState(false);

  const load = async () => {
    await refetch();
    setDraft(null);
  };

  /** Saves the changed sections, each over its version in `base` (the loaded ones, unless saving over newer ones). */
  const save = async (base: LiveSections | null = sections) => {
    if (!draft || !base) return;
    setIsSaving(true);
    try {
      const values = fromForm(draft, base);
      const bases = base as unknown as Record<string, SectionView<unknown>>;
      for (const [name, value] of Object.entries(values)) {
        if (same(value, bases[name].value)) continue;
        await customInstance(`${URL}/${name}`, {
          method: "PUT",
          data: { value, expectedVersion: bases[name].version },
        });
      }
      await queryClient.invalidateQueries({ queryKey: LIVE_QUERY_KEY });
      setDraft(null);
      toast.success("Runtime settings saved");
    } catch (err) {
      if (isConflict(err)) {
        conflictToast(
          () => load(),
          async () => save(await fetchSections()),
        );
      } else {
        toast.error(err instanceof Error ? err.message : "The settings were not saved");
      }
    } finally {
      setIsSaving(false);
    }
  };

  if (!view || !draft) return null;

  const changed = !same(draft, view.value);
  const set = <K extends keyof AgentLive>(key: K, value: AgentLive[K]) =>
    setDraft({ ...draft, [key]: value });

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <p className="text-sm font-semibold">Runtime settings</p>
          <p className="text-xs text-muted-foreground">
            They apply at once, without a restart.{" "}
            {savedVersion
              ? `Saved, version ${savedVersion}.`
              : "Still the ones of the config file."}
          </p>
        </div>
        <div className="flex gap-2">
          {changed && <Badge variant="outline">unsaved changes</Badge>}
          <Button
            variant="outline"
            size="sm"
            disabled={!changed || isSaving}
            onClick={() => setDraft(null)}
          >
            <RotateCcw className="mr-1 h-3.5 w-3.5" />
            Undo
          </Button>
          <Button size="sm" disabled={!changed || isSaving} onClick={() => save()}>
            <Save className="mr-1 h-3.5 w-3.5" />
            Save
          </Button>
        </div>
      </div>

      <Section
        icon={ShieldCheck}
        title="Credentials asked to peers"
        text="What a peer must present when it asks this agent for access."
      >
        <Requirements value={draft.vcs_requested} onChange={(v) => set("vcs_requested", v)} />
      </Section>

      <Section
        icon={KeyRound}
        title="GNAP client"
        text="How this agent introduces itself to the agents it calls."
      >
        <Field label="Class" hint="Sent as the client's class_id; peers show it as its nick.">
          <Input
            list="class-ids"
            value={draft.class_id}
            onChange={(e) => set("class_id", e.target.value)}
            className="max-w-xs"
          />
          <datalist id="class-ids">
            <option value="Consumer" />
            <option value="Provider" />
          </datalist>
        </Field>
      </Section>

      {draft.legal_person && (
        <Section
          icon={Building2}
          title="Gaia-X legal person"
          text="The company in the LegalPerson credential this agent issues about itself."
        >
          <LegalPersonForm value={draft.legal_person} onChange={(v) => set("legal_person", v)} />
        </Section>
      )}

      <Section
        icon={Waypoints}
        title="Dataplane"
        text="Defaults of the transfers this agent serves."
      >
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
          <Field label="Proxy retries" hint="For streams; a connector can set its own.">
            <Input
              type="number"
              min={0}
              value={draft.proxy_max_retries}
              onChange={(e) => set("proxy_max_retries", Math.max(0, Number(e.target.value) || 0))}
              className="max-w-32"
            />
          </Field>
          <Field
            label="Policy L1 cache TTL (s)"
            hint="How long the PEP reuses a non-stateful group load (0 = live; connectors can override it)."
          >
            <Input
              type="number"
              min={0}
              max={3600}
              value={draft.policy_cache_ttl_secs ?? 10}
              onChange={(e) => {
                const parsed = e.target.value === "" ? 0 : Number(e.target.value);
                const clamped = Number.isFinite(parsed)
                  ? Math.min(3600, Math.max(0, Math.trunc(parsed)))
                  : 10;
                set("policy_cache_ttl_secs", clamped);
              }}
              className="max-w-32 font-mono"
            />
          </Field>
        </div>
      </Section>
    </div>
  );
};

const Section = ({
  icon: Icon,
  title,
  text,
  children,
}: {
  icon: React.ComponentType<{ className?: string }>;
  title: string;
  text: string;
  children: React.ReactNode;
}) => (
  <div className="p-4 rounded-2xl border border-line bg-surface-1 shadow-xs space-y-3">
    <div className="flex items-start gap-2">
      <Icon className="mt-0.5 h-4 w-4 text-primary" />
      <div>
        <p className="text-sm font-semibold">{title}</p>
        <p className="text-xs text-muted-foreground">{text}</p>
      </div>
    </div>
    {children}
  </div>
);

const Field = ({
  label,
  hint,
  children,
}: {
  label: string;
  hint?: string;
  children: React.ReactNode;
}) => (
  <div className="space-y-1">
    <Label className="text-xs font-medium">{label}</Label>
    {children}
    {hint && <p className="text-2xs text-muted-foreground">{hint}</p>}
  </div>
);

const TypeChip = ({ type, onRemove }: { type: string; onRemove?: () => void }) => (
  <span className="inline-flex items-center gap-1 rounded-sm border border-primary/30 bg-primary/10 px-2 py-0.5 text-xs font-mono">
    {type}
    {onRemove && (
      <button
        type="button"
        onClick={onRemove}
        className="opacity-60 hover:opacity-100"
        aria-label={`Remove ${type}`}
      >
        <X className="h-3 w-3" />
      </button>
    )}
  </span>
);

/** The credentials asked for: one row each, with its types as chips. */
const Requirements = ({
  value,
  onChange,
}: {
  value: VcRequirement[];
  onChange: (v: VcRequirement[]) => void;
}) => {
  const [text, setText] = useState("");
  const replace = (i: number, req: VcRequirement | null) =>
    onChange(
      req === null ? value.filter((_, j) => j !== i) : value.map((r, j) => (j === i ? req : r)),
    );

  /** One type, or several separated by commas as "any one of them". */
  const add = () => {
    const types = text
      .split(",")
      .map((t) => t.trim())
      .filter(Boolean);
    if (types.length === 0) return;
    onChange([...value, types.length === 1 ? types[0] : types]);
    setText("");
  };

  return (
    <div className="space-y-2">
      {value.length === 0 && <p className="text-xs text-muted-foreground">Nothing is asked.</p>}
      {value.map((req, i) => (
        <div
          key={i}
          className="flex flex-wrap items-center gap-2 rounded-xl border border-line p-2"
        >
          {typeof req === "string" ? (
            <TypeChip type={req} />
          ) : Array.isArray(req) ? (
            <>
              <span className="text-xs text-muted-foreground">Any one of</span>
              {req.map((t, k) => (
                <TypeChip
                  key={t}
                  type={t}
                  onRemove={
                    req.length > 1
                      ? () => {
                          const rest = req.filter((_, n) => n !== k);
                          replace(i, rest.length === 1 ? rest[0] : rest);
                        }
                      : undefined
                  }
                />
              ))}
            </>
          ) : (
            <>
              <span className="text-xs text-muted-foreground">One of these options</span>
              {req.one_of.map((option, k) => (
                <span key={k} className="inline-flex items-center gap-1">
                  {k > 0 && <span className="text-xs text-muted-foreground">or</span>}
                  {(Array.isArray(option) ? option : [option]).map((t, n) => (
                    <span key={t} className="inline-flex items-center gap-1">
                      {n > 0 && <span className="text-xs text-muted-foreground">+</span>}
                      <TypeChip type={t} />
                    </span>
                  ))}
                </span>
              ))}
            </>
          )}
          <button
            type="button"
            onClick={() => replace(i, null)}
            className="ml-auto text-muted-foreground hover:text-destructive"
            aria-label="Remove this credential"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
      ))}
      <div className="flex gap-2">
        <Input
          list="vc-types"
          value={text}
          placeholder="gx:LegalPerson, or several separated by commas for any one of them"
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && add()}
        />
        <datalist id="vc-types">
          {KNOWN_TYPES.map((t) => (
            <option key={t} value={t} />
          ))}
        </datalist>
        <Button variant="outline" size="sm" onClick={add} disabled={!text.trim()}>
          <Plus className="mr-1 h-3.5 w-3.5" />
          Add
        </Button>
      </div>
    </div>
  );
};

const AddressForm = ({ value, onChange }: { value: Address; onChange: (v: Address) => void }) => {
  const field = (key: keyof Address, label: string, className = "") => (
    <div className={`space-y-1 ${className}`}>
      <Label className="text-2xs text-muted-foreground">{label}</Label>
      <Input
        value={value[key] ?? ""}
        onChange={(e) => onChange({ ...value, [key]: e.target.value || null })}
      />
    </div>
  );
  return (
    <div className="grid grid-cols-2 md:grid-cols-6 gap-2">
      {field("street_address", "Street", "col-span-2 md:col-span-3")}
      {field("postal_code", "Postal code", "md:col-span-1")}
      {field("locality", "Locality", "md:col-span-2")}
      {field("country_code", "Country code (ISO)", "md:col-span-2")}
      {field("country_name", "Country", "md:col-span-2")}
    </div>
  );
};

const LegalPersonForm = ({
  value,
  onChange,
}: {
  value: LegalPerson;
  onChange: (v: LegalPerson) => void;
}) => {
  const sameHq = same(value.legal_address, value.headquarters_address);
  return (
    <div className="space-y-3">
      <Field label="Name">
        <Input value={value.name} onChange={(e) => onChange({ ...value, name: e.target.value })} />
      </Field>
      <Field label="Description">
        <Textarea
          className="min-h-16 text-sm"
          value={value.description ?? ""}
          onChange={(e) => onChange({ ...value, description: e.target.value || null })}
        />
      </Field>
      <Field label="Legal address">
        <AddressForm
          value={value.legal_address}
          onChange={(a) =>
            onChange({
              ...value,
              legal_address: a,
              headquarters_address: sameHq ? a : value.headquarters_address,
            })
          }
        />
      </Field>
      <label className="flex items-center gap-2 text-xs">
        <Checkbox
          checked={sameHq}
          onCheckedChange={(checked) =>
            onChange({
              ...value,
              headquarters_address: checked
                ? value.legal_address
                : { ...value.legal_address, street_address: null },
            })
          }
        />
        Headquarters at the legal address
      </label>
      {!sameHq && (
        <Field label="Headquarters address">
          <AddressForm
            value={value.headquarters_address}
            onChange={(a) => onChange({ ...value, headquarters_address: a })}
          />
        </Field>
      )}
    </div>
  );
};
