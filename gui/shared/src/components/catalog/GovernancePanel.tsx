// Governance of a catalog resource: who sees it and who may negotiate it, by credentials or DID.

import React, { useEffect, useMemo, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { Eye, Handshake, Info, Plus, Search, Trash2, X } from "lucide-react";
import { Badge, Button, encodePathId, QueryPanel, TagInput, Textarea } from "@eunomia/ui";
import {
  getGetGovernancePolicyQueryKey,
  getGovernanceGrants,
  useDeleteGovernancePolicy,
  useGetGovernancePolicy,
  usePutGovernancePolicy,
} from "shared/src/data/orval/governance/governance";
import type { CatalogGovernance, GovernancePolicy } from "shared/src/data/orval/model";
import { reasonsOf } from "shared/src/data/orval-mutator";
import { useParticipantDirectory } from "shared/src/data/useParticipantDirectory";
import { FormField } from "shared/src/components/catalog/DcatFields";
import {
  GovernanceDocument,
  type Alternative,
  type GovernanceForm,
} from "shared/src/data/governanceDocument";

const CAPABILITIES = [
  { key: "discover", label: "See" },
  { key: "negotiate", label: "Negotiate" },
] as const;

/** What each kind of alternative starts as, and the button that adds it. */
const KINDS: { label: string; title: string; empty: Alternative }[] = [
  {
    label: "Credentials",
    title: "Holders of credentials",
    empty: { kind: "credentials", all: [], any: [] },
  },
  {
    label: "Participants",
    title: "These participants",
    empty: { kind: "participants", participants: [] },
  },
  { label: "Everyone", title: "Every participant", empty: { kind: "everyone" } },
];

interface Props {
  /** The catalog, dataset or distribution governed. */
  resourceId: string;
  noun: string;
}

/** Edits the governance of a resource and checks what a participant is granted over it. */
export function GovernancePanel({ resourceId, noun }: Props) {
  const queryClient = useQueryClient();
  const { data, isPending, refetch } = useGetGovernancePolicy(resourceId);
  /** Why the agent refused the last save, each reason led by its policy code. */
  const [refused, setRefused] = useState<string[]>([]);
  // Reported in the panel, so the global toast stays quiet.
  const put = usePutGovernancePolicy({
    mutation: { onError: (error) => setRefused(reasonsOf(error)) },
  });
  const remove = useDeleteGovernancePolicy();
  const stored = data?.status === 200 ? data.data : undefined;
  const missing = data?.status === 404;

  const read = useMemo(() => (stored ? GovernanceDocument.read(stored.content) : null), [stored]);
  const [form, setForm] = useState<GovernanceForm>(GovernanceDocument.OPEN);
  const [json, setJson] = useState("");
  const [asJson, setAsJson] = useState(false);

  useEffect(() => {
    const next = read ?? GovernanceDocument.OPEN;
    setForm(next);
    setJson(JSON.stringify(stored?.content ?? GovernanceDocument.write(next), null, 2));
    setAsJson(!!stored && !read);
    setRefused([]);
  }, [stored, read]);

  const refresh = () =>
    queryClient.invalidateQueries({ queryKey: getGetGovernancePolicyQueryKey(resourceId) });

  const save = async () => {
    if (!asJson && [...form.see, ...form.negotiate].some(GovernanceDocument.incomplete)) {
      toast.error("An alternative names nothing yet: add its values with Enter, or remove it.");
      return;
    }
    setRefused([]);
    let content: Record<string, unknown>;
    try {
      content = asJson ? JSON.parse(json) : GovernanceDocument.write(form);
    } catch {
      toast.error("The JSON does not parse.");
      return;
    }
    try {
      await put.mutateAsync({ id: resourceId, data: content });
      toast.success(`Governance of the ${noun} saved.`);
      await refresh();
    } catch {
      // Shown by the mutation's onError.
    }
  };

  const open = async () => {
    try {
      await remove.mutateAsync({ id: resourceId });
      toast.success(`The ${noun} is governed by what it hangs from again.`);
      await refresh();
    } catch (e) {
      toast.error(e instanceof Error ? e.message : String(e));
    }
  };

  /** Credential types named in this form and in the governance already loaded in this session. */
  const credentialTypes = useMemo(() => {
    const loaded = queryClient
      .getQueriesData<{ status: number; data: GovernancePolicy }>({
        predicate: ({ queryKey }) => String(queryKey[0]).includes("/governance/"),
      })
      .map(([, res]) => (res?.status === 200 ? GovernanceDocument.read(res.data.content) : null))
      .flatMap((other) => (other ? GovernanceDocument.credentials(other) : []));
    return [...new Set([...GovernanceDocument.credentials(form), ...loaded])].sort();
  }, [queryClient, form]);

  const switchMode = () => {
    if (!asJson) {
      setJson(JSON.stringify(GovernanceDocument.write(form), null, 2));
      setAsJson(true);
      return;
    }
    try {
      const next = GovernanceDocument.read(JSON.parse(json));
      if (!next) {
        toast.error("This policy says more than the form can show: keep editing it as JSON.");
        return;
      }
      setForm(next);
      setAsJson(false);
    } catch {
      toast.error("The JSON does not parse.");
    }
  };

  const openToAll = form.negotiate.some((a) => a.kind === "everyone");

  return (
    <QueryPanel pending={isPending} failed={!stored && !missing} retry={refetch}>
      <div className="space-y-6">
        <div className="space-y-2 rounded-lg border border-line p-4 text-sm text-foreground-300">
          <p>
            Governance is internal: it decides which participants see this {noun} and which may
            negotiate it, and is never published. The terms of use are its offers, under{" "}
            <em>Access policies</em>.
          </p>
          <p>
            {stored ? (
              <>
                This {noun} has its own governance (version {stored.version}). A participant needs a
                capability from it <em>and</em> from every catalog it hangs from.
              </>
            ) : (
              <>
                No governance of its own: the {noun} grants what the catalogs it hangs from grant.
                With none anywhere, every participant may see and negotiate it.
              </>
            )}
          </p>
        </div>

        <div className="flex justify-end">
          <Button size="sm" variant="ghost" onClick={switchMode}>
            {asJson ? "Edit as form" : "Edit as JSON"}
          </Button>
        </div>

        {asJson ? (
          <FormField
            label="ODRL permissions"
            hint="Only permissions, with action eunomia:discover or eunomia:negotiate."
          >
            <Textarea
              className="min-h-64 font-mono text-xs"
              value={json}
              onChange={(e) => setJson(e.target.value)}
            />
          </FormField>
        ) : (
          <div className="space-y-4">
            <p className="flex items-start gap-2 text-sm text-foreground-300">
              <Info className="mt-0.5 h-4 w-4 shrink-0" />
              Meeting one alternative is enough. Whoever may negotiate also sees the {noun}, so
              there is no need to repeat them under See.
            </p>
            <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
              <Section
                icon={<Eye className="h-4 w-4" />}
                label="See"
                help="They find it in the catalog. To anyone else it does not exist (404)."
                alternatives={form.see}
                nobody={
                  openToAll
                    ? "Every participant may negotiate it, so every participant sees it."
                    : "Nobody else: only those who may negotiate it see it."
                }
                credentialTypes={credentialTypes}
                onChange={(see) => setForm((f) => ({ ...f, see }))}
              />
              <Section
                icon={<Handshake className="h-4 w-4" />}
                label="Negotiate"
                help="They may ask for an agreement over it. Those who only see it are refused (403)."
                alternatives={form.negotiate}
                nobody="Nobody may negotiate it."
                credentialTypes={credentialTypes}
                onChange={(negotiate) => setForm((f) => ({ ...f, negotiate }))}
              />
            </div>
            <p className="text-sm">
              <span className="text-foreground-300">Result: </span>
              {GovernanceDocument.summary(form)}
            </p>
          </div>
        )}

        {refused.length > 0 && (
          <div role="alert" className="space-y-1 rounded-lg border border-danger-500 p-4 text-sm">
            <p className="font-medium text-danger-700 dark:text-danger-300">
              The agent did not save it
            </p>
            <ul className="list-disc pl-5">
              {refused.map((reason) => (
                <li key={reason}>{reason}</li>
              ))}
            </ul>
          </div>
        )}

        <div className="flex justify-end gap-2">
          {stored && (
            <Button variant="outline_destructive" onClick={open} disabled={remove.isPending}>
              <Trash2 /> Remove governance
            </Button>
          )}
          <Button onClick={save} disabled={put.isPending}>
            Save governance
          </Button>
        </div>

        <GrantsCheck key={stored?.version ?? 0} resourceId={resourceId} />
      </div>
    </QueryPanel>
  );
}

interface SectionProps {
  icon: React.ReactNode;
  label: string;
  help: string;
  alternatives: Alternative[];
  /** What it means to have no alternatives. */
  nobody: string;
  credentialTypes: string[];
  onChange: (alternatives: Alternative[]) => void;
}

/** Who a capability is granted to: a list of alternatives, each of them enough. */
function Section({
  icon,
  label,
  help,
  alternatives,
  nobody,
  credentialTypes,
  onChange,
}: SectionProps) {
  return (
    <section aria-label={label} className="space-y-3 rounded-lg border border-line p-4">
      <div className="flex items-center gap-2 font-medium">
        {icon}
        {label}
      </div>
      <p className="text-sm text-foreground-300">{help}</p>
      {alternatives.length === 0 && (
        <p className="rounded-md border border-dashed border-line p-3 text-sm">{nobody}</p>
      )}
      {alternatives.map((alternative, i) => (
        <React.Fragment key={i}>
          {i > 0 && <p className="text-center text-xs uppercase text-foreground-300">or</p>}
          <AlternativeCard
            alternative={alternative}
            credentialTypes={credentialTypes}
            onChange={(next) => onChange(alternatives.map((a, j) => (j === i ? next : a)))}
            onRemove={() => onChange(alternatives.filter((_, j) => j !== i))}
          />
        </React.Fragment>
      ))}
      <div className="flex flex-wrap gap-2">
        {KINDS.map(({ label: kind, empty }) => (
          <Button
            key={kind}
            size="sm"
            variant="outline"
            disabled={empty.kind === "everyone" && alternatives.some((a) => a.kind === "everyone")}
            onClick={() => onChange([...alternatives, empty])}
          >
            <Plus /> {kind}
          </Button>
        ))}
      </div>
    </section>
  );
}

interface AlternativeProps {
  alternative: Alternative;
  credentialTypes: string[];
  onChange: (alternative: Alternative) => void;
  onRemove: () => void;
}

function AlternativeCard({ alternative, credentialTypes, onChange, onRemove }: AlternativeProps) {
  const participants = useParticipantOptions();
  const types = credentialTypes.map((type) => ({ value: type, label: type }));
  const title = KINDS.find((k) => k.empty.kind === alternative.kind)?.title;
  return (
    <div className="space-y-3 rounded-md border border-line p-3">
      <div className="flex items-center justify-between text-sm font-medium">
        {title}
        <Button size="icon" variant="ghost" aria-label={`Remove: ${title}`} onClick={onRemove}>
          <X />
        </Button>
      </div>
      {alternative.kind === "credentials" && (
        <>
          <FormField label="All of these" hint="Types of verified credentials, one per chip.">
            <TagInput
              value={alternative.all}
              onChange={(all) => onChange({ ...alternative, all })}
              options={types}
              placeholder="gx:LegalParticipant"
            />
          </FormField>
          <FormField label="And any of these" hint="Optional: one of them is enough.">
            <TagInput
              value={alternative.any}
              onChange={(any) => onChange({ ...alternative, any })}
              options={types}
              placeholder="eunomia:Iso27001"
            />
          </FormField>
        </>
      )}
      {alternative.kind === "participants" && (
        <TagInput
          value={alternative.participants}
          onChange={(ids) => onChange({ ...alternative, participants: ids })}
          options={participants}
          placeholder="did:web:…"
        />
      )}
    </div>
  );
}

/** The participants this agent knows, to pick by nickname. */
function useParticipantOptions() {
  const { byId } = useParticipantDirectory();
  return [...byId.values()].map((p) => ({
    value: p.participant_id,
    label: p.participant_nick ?? p.participant_id,
  }));
}

/** What governance grants one participant, with the reasons for what it does not. */
function GrantsCheck({ resourceId }: { resourceId: string }) {
  const [peer, setPeer] = useState<string[]>([]);
  const [result, setResult] = useState<CatalogGovernance | null>(null);
  const [busy, setBusy] = useState(false);
  const options = useParticipantOptions();

  const check = async () => {
    const id = peer[0];
    if (!id) return;
    setBusy(true);
    try {
      const res = await getGovernanceGrants(resourceId, encodePathId(id));
      if (res.status === 200) setResult(res.data);
      else toast.error(`The check failed (HTTP ${res.status}).`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="space-y-3 rounded-lg border border-dashed border-line p-4">
      <div className="font-medium">Check a participant</div>
      <div className="flex items-start gap-2">
        <div className="flex-1">
          <TagInput
            value={peer}
            onChange={(v) => {
              setPeer(v.slice(-1));
              setResult(null);
            }}
            options={options}
            placeholder="did:web:…"
          />
        </div>
        <Button variant="outline" onClick={check} disabled={busy || peer.length === 0}>
          <Search /> Check
        </Button>
      </div>
      {result && (
        <div className="space-y-2 text-sm">
          <div className="flex gap-2">
            {CAPABILITIES.map(({ key, label }) => (
              <Badge key={key} variant={result.capabilities.includes(key) ? "success" : "outline"}>
                {label}: {result.capabilities.includes(key) ? "granted" : "not granted"}
              </Badge>
            ))}
          </div>
          {result.reasons.length > 0 && (
            <ul className="list-disc pl-5 text-foreground-300">
              {result.reasons.map((r) => (
                <li key={r}>{r}</li>
              ))}
            </ul>
          )}
        </div>
      )}
    </div>
  );
}
