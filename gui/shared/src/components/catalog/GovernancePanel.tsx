// Governance of a catalog resource: which participants may negotiate it and which only see it.

import React, { useEffect, useMemo, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { Eye, Handshake, Search, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  encodePathId,
  QueryPanel,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  TagInput,
  Textarea,
} from "@eunomia/ui";
import {
  getGetGovernancePolicyQueryKey,
  getGovernanceGrants,
  useDeleteGovernancePolicy,
  useGetGovernancePolicy,
  usePutGovernancePolicy,
} from "shared/src/data/orval/governance/governance";
import type { CatalogGovernance } from "shared/src/data/orval/model";
import { useParticipantDirectory } from "shared/src/data/useParticipantDirectory";
import { FormField } from "shared/src/components/catalog/DcatFields";
import {
  GovernanceDocument,
  type GovernanceForm,
  type Grant,
  type Grantee,
} from "shared/src/data/governanceDocument";

const CAPABILITIES = [
  { key: "discover", label: "See" },
  { key: "negotiate", label: "Negotiate" },
] as const;

interface Props {
  /** The catalog, dataset or distribution governed. */
  resourceId: string;
  noun: string;
}

/** Edits the governance of a resource and checks what a participant is granted over it. */
export function GovernancePanel({ resourceId, noun }: Props) {
  const queryClient = useQueryClient();
  const { data, isPending, refetch } = useGetGovernancePolicy(resourceId);
  const put = usePutGovernancePolicy();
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
  }, [stored, read]);

  const refresh = () =>
    queryClient.invalidateQueries({ queryKey: getGetGovernancePolicyQueryKey(resourceId) });

  const save = async () => {
    const empty = (g: Grant) => g.who === "listed" && g.participants.length === 0;
    if (!asJson && (empty(form.negotiate) || empty(form.seeAlso))) {
      toast.error("Add at least one participant, or choose another option.");
      return;
    }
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
    } catch (e) {
      toast.error(e instanceof Error ? e.message : String(e));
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

  const set = (key: keyof GovernanceForm, grant: Partial<Grant>) =>
    setForm((f) => ({ ...f, [key]: { ...f[key], ...grant } }));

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
          <Button size="sm" variant="ghost" onClick={() => setAsJson((v) => !v)}>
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
            <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
              <GrantCard
                icon={<Handshake className="h-4 w-4" />}
                label="Who may negotiate"
                help="They see the dataset and may ask for an agreement over it."
                grant={form.negotiate}
                choices={{ everyone: "Every participant", listed: "Only these", nobody: "Nobody" }}
                onChange={(grant) => set("negotiate", grant)}
              />
              {form.negotiate.who === "everyone" ? (
                <div className="space-y-3 rounded-lg border border-dashed border-line p-4">
                  <div className="flex items-center gap-2 font-medium">
                    <Eye className="h-4 w-4" /> Who else may see it
                  </div>
                  <p className="text-sm text-foreground-300">
                    Nobody else: every participant may negotiate, so every participant sees it.
                  </p>
                </div>
              ) : (
                <GrantCard
                  icon={<Eye className="h-4 w-4" />}
                  label="Who else may see it"
                  help="They see it in the catalog, but a contract request from them is refused (403). To anyone else it does not exist (404)."
                  grant={form.seeAlso}
                  choices={{
                    everyone: "Every other participant",
                    listed: "Also these",
                    nobody: "Nobody else",
                  }}
                  onChange={(grant) => set("seeAlso", grant)}
                />
              )}
            </div>
            <p className="text-sm">
              <span className="text-foreground-300">Result: </span>
              {GovernanceDocument.summary(form)}
            </p>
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

        <GrantsCheck resourceId={resourceId} />
      </div>
    </QueryPanel>
  );
}

interface CardProps {
  icon: React.ReactNode;
  label: string;
  help: string;
  grant: Grant;
  choices: Record<Grantee, string>;
  onChange: (grant: Partial<Grant>) => void;
}

function GrantCard({ icon, label, help, grant, choices, onChange }: CardProps) {
  const { byId } = useParticipantDirectory();
  const options = [...byId.values()].map((p) => ({
    value: p.participant_id,
    label: p.participant_nick ? `${p.participant_nick} (${p.participant_id})` : p.participant_id,
  }));
  return (
    <div className="space-y-3 rounded-lg border border-line p-4">
      <div className="flex items-center gap-2 font-medium">
        {icon}
        {label}
      </div>
      <p className="text-sm text-foreground-300">{help}</p>
      <Select value={grant.who} onValueChange={(who) => onChange({ who: who as Grantee })}>
        <SelectTrigger>
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          {(Object.keys(choices) as Grantee[]).map((who) => (
            <SelectItem key={who} value={who}>
              {choices[who]}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
      {grant.who === "listed" && (
        <TagInput
          value={grant.participants}
          onChange={(participants) => onChange({ participants })}
          options={options}
          placeholder="did:web:…"
        />
      )}
    </div>
  );
}

/** What governance grants one participant, with the reasons for what it does not. */
function GrantsCheck({ resourceId }: { resourceId: string }) {
  const [peer, setPeer] = useState<string[]>([]);
  const [result, setResult] = useState<CatalogGovernance | null>(null);
  const [busy, setBusy] = useState(false);
  const { byId } = useParticipantDirectory();
  const options = [...byId.values()].map((p) => ({
    value: p.participant_id,
    label: p.participant_nick ? `${p.participant_nick} (${p.participant_id})` : p.participant_id,
  }));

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
