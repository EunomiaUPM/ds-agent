// Governance of a catalog resource: which participants may discover it and which may negotiate.

import { useEffect, useMemo, useState } from "react";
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

/** Who a capability is granted to. */
type Grantee = "everyone" | "listed" | "nobody";

interface Grant {
  who: Grantee;
  participants: string[];
}

interface GovernanceForm {
  discover: Grant;
  negotiate: Grant;
}

type Capability = keyof GovernanceForm;

const CAPABILITIES: { key: Capability; action: string; label: string; help: string }[] = [
  {
    key: "discover",
    action: "eunomia:discover",
    label: "Discover",
    help: "Sees the resource in the catalog. Anyone else gets a 404, as if it did not exist.",
  },
  {
    key: "negotiate",
    action: "eunomia:negotiate",
    label: "Negotiate",
    help: "May ask for an agreement over it. Negotiating includes discovering.",
  },
];

/** The ODRL a governance form writes, and the form an ODRL document reads as, when it can. */
class GovernanceDocument {
  static readonly OPEN: GovernanceForm = {
    discover: { who: "everyone", participants: [] },
    negotiate: { who: "everyone", participants: [] },
  };

  static write(form: GovernanceForm): Record<string, unknown> {
    const permission = CAPABILITIES.flatMap(({ key, action }) => {
      const grant = form[key];
      if (grant.who === "nobody") return [];
      if (grant.who === "everyone") return [{ action }];
      return [
        {
          action,
          constraint: [
            {
              leftOperand: "eunomia:participant",
              operator: "isAnyOf",
              rightOperand: grant.participants.map((id) => ({ "@id": id })),
            },
          ],
        },
      ];
    });
    return { permission };
  }

  /** None when the document says more than this form can show; it is edited as JSON then. */
  static read(content: unknown): GovernanceForm | null {
    const doc = (content ?? {}) as Record<string, unknown>;
    if (doc.prohibition) return null;
    const rules = Array.isArray(doc.permission) ? doc.permission : [];
    const form: GovernanceForm = {
      discover: { who: "nobody", participants: [] },
      negotiate: { who: "nobody", participants: [] },
    };
    for (const rule of rules as Record<string, unknown>[]) {
      const key = CAPABILITIES.find((c) => GovernanceDocument.same(rule.action, c.action))?.key;
      if (!key || form[key].who !== "nobody") return null;
      const constraints = Array.isArray(rule.constraint) ? rule.constraint : [];
      if (constraints.length === 0) {
        form[key] = { who: "everyone", participants: [] };
        continue;
      }
      const ids = GovernanceDocument.participants(constraints as Record<string, unknown>[]);
      if (!ids) return null;
      form[key] = { who: "listed", participants: ids };
    }
    // A negotiate grant also lets its holders discover; the form shows what was written.
    return form;
  }

  private static same(action: unknown, key: string): boolean {
    const name = key.split(":")[1];
    return action === key || (typeof action === "string" && action.endsWith(`/${name}`));
  }

  private static participants(constraints: Record<string, unknown>[]): string[] | null {
    if (constraints.length !== 1) return null;
    const [c] = constraints;
    if (!String(c.leftOperand ?? "").endsWith("participant")) return null;
    const values = Array.isArray(c.rightOperand) ? c.rightOperand : [c.rightOperand];
    const ids = values.map((v) =>
      typeof v === "string" ? v : ((v as Record<string, unknown>)?.["@id"] as string | undefined),
    );
    return ids.every((id): id is string => !!id) ? ids : null;
  }
}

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

  const set = (key: Capability, grant: Partial<Grant>) =>
    setForm((f) => ({ ...f, [key]: { ...f[key], ...grant } }));

  return (
    <QueryPanel pending={isPending} failed={!stored && !missing} retry={refetch}>
      <div className="space-y-6">
        <div className="rounded-lg border border-line p-4 text-sm text-foreground-300">
          {stored ? (
            <>
              This {noun} has its own governance (version {stored.version}). A participant needs a
              capability from it <em>and</em> from every catalog it hangs from.
            </>
          ) : (
            <>
              No governance of its own: the {noun} grants what the catalogs it hangs from grant.
              With none anywhere, every participant may discover and negotiate.
            </>
          )}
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
          <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
            {CAPABILITIES.map(({ key, label, help }) => (
              <CapabilityCard
                key={key}
                label={label}
                help={help}
                grant={form[key]}
                onChange={(grant) => set(key, grant)}
              />
            ))}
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
  label: string;
  help: string;
  grant: Grant;
  onChange: (grant: Partial<Grant>) => void;
}

function CapabilityCard({ label, help, grant, onChange }: CardProps) {
  const { byId } = useParticipantDirectory();
  const options = [...byId.values()].map((p) => ({
    value: p.participant_id,
    label: p.participant_id,
  }));
  return (
    <div className="space-y-3 rounded-lg border border-line p-4">
      <div className="flex items-center gap-2 font-medium">
        {label === "Discover" ? <Eye className="h-4 w-4" /> : <Handshake className="h-4 w-4" />}
        {label}
      </div>
      <p className="text-sm text-foreground-300">{help}</p>
      <Select value={grant.who} onValueChange={(who) => onChange({ who: who as Grantee })}>
        <SelectTrigger>
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          <SelectItem value="everyone">Every participant</SelectItem>
          <SelectItem value="listed">Only these participants</SelectItem>
          <SelectItem value="nobody">Nobody</SelectItem>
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
    label: p.participant_id,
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
