// Governance of a catalog or dataset: who sees it and who may negotiate it, on the same canvas
// offers are written on.

import { useEffect, useMemo, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { Info, Search, Trash2 } from "lucide-react";
import { Badge, Button, encodePathId, QueryPanel, TagInput, Textarea } from "@eunomia/ui";
import {
  getGovernanceGrants,
  useDeleteGovernancePolicy,
  useGetGovernancePolicy,
  usePutGovernancePolicy,
} from "shared/src/data/orval/governance/governance";
import type { CatalogGovernance } from "shared/src/data/orval/model";
import { reasonsOf } from "shared/src/data/orval-mutator";
import { CatalogResources } from "shared/src/data/catalogResources";
import { PolicyTemplateApi } from "shared/src/data/policyTemplateApi";
import { useOperandSuggestions } from "shared/src/data/useOperandSuggestions";
import { usePolicyLibrary } from "shared/src/data/usePolicyLibrary";
import { FormField } from "shared/src/components/catalog/DcatFields";
import { PolicyBuilder } from "shared/src/components/policy/builder/PolicyBuilder";
import { PolicyTreeOps, type PolicyTree } from "shared/src/components/policy/builder/policyTree";
import { GovernanceDocument } from "shared/src/data/governanceDocument";
import type { usePolicyChange } from "./usePolicyChange";

const CAPABILITIES = [
  { key: "discover", label: "See" },
  { key: "negotiate", label: "Negotiate" },
] as const;

interface Props {
  /** The catalog or dataset governed. */
  resourceId: string;
  noun: "catalog" | "dataset";
  /** Makes a change, asking first when datasets below are affected. */
  change: ReturnType<typeof usePolicyChange>["change"];
}

/** Edits the governance of a resource and checks what a participant is granted over it. */
export function GovernancePanel({ resourceId, noun, change }: Props) {
  const queryClient = useQueryClient();
  const { data, isPending, refetch } = useGetGovernancePolicy(resourceId);
  const { templates, pending: loadingLibrary } = usePolicyLibrary();
  /** Why the agent refused the last save, each reason led by its policy code. */
  const [refused, setRefused] = useState<string[]>([]);
  // Reported in the panel, so the global toast stays quiet.
  const put = usePutGovernancePolicy({
    mutation: { onError: (error) => setRefused(reasonsOf(error)) },
  });
  const remove = useDeleteGovernancePolicy();
  const stored = data?.status === 200 ? data.data : undefined;
  const missing = data?.status === 404;

  const read = useMemo(
    () => (stored && !loadingLibrary ? GovernanceDocument.read(stored.content, templates) : null),
    [stored, templates, loadingLibrary],
  );
  const [tree, setTree] = useState<PolicyTree>(GovernanceDocument.open);
  const [json, setJson] = useState("");
  const [asJson, setAsJson] = useState(false);

  useEffect(() => {
    if (loadingLibrary) return;
    setTree(read ?? GovernanceDocument.open());
    setJson(JSON.stringify(stored?.content ?? {}, null, 2));
    setAsJson(!!stored && !read);
    setRefused([]);
  }, [stored, read, loadingLibrary]);

  const problem = asJson ? undefined : PolicyTreeOps.problems(tree, "governance")[0];

  /** The canvas as the plain ODRL to store; the agent flattens its library pieces. */
  const compose = async () => {
    if (tree.permission.length === 0) return GovernanceDocument.write();
    const parts = PolicyTreeOps.parts(tree, "governance");
    return GovernanceDocument.write((await PolicyTemplateApi.previewParts(parts)).odrl);
  };

  const save = async () => {
    setRefused([]);
    let content: Record<string, unknown>;
    try {
      content = asJson ? JSON.parse(json) : await compose();
    } catch (e) {
      toast.error(asJson ? "The JSON does not parse." : String((e as Error).message));
      return;
    }
    await change({
      title: `Change the governance of this ${noun}?`,
      description: "It decides who sees and who may negotiate everything below it.",
      confirmLabel: "Save governance",
      run: async () => {
        try {
          await put.mutateAsync({ id: resourceId, data: content });
        } catch {
          // Shown by the mutation's onError.
          return;
        }
        toast.success(`Governance of the ${noun} saved.`);
        await CatalogResources.invalidate(queryClient);
      },
    });
  };

  const open = () =>
    change({
      title: `Remove the governance of this ${noun}?`,
      description:
        "Only the catalogs above decide then; with no governance in them, every participant sees and may negotiate it.",
      confirmLabel: "Remove governance",
      destructive: true,
      always: true,
      run: async () => {
        await remove.mutateAsync({ id: resourceId });
        toast.success(`The ${noun} has no governance of its own now.`);
        await CatalogResources.invalidate(queryClient);
      },
    });

  const switchMode = async () => {
    try {
      if (!asJson) {
        setJson(JSON.stringify(await compose(), null, 2));
        setAsJson(true);
        return;
      }
      const next = GovernanceDocument.read(JSON.parse(json), templates);
      if (!next) {
        toast.error("This policy says more than the library can: keep editing it as JSON.");
        return;
      }
      setTree(next);
      setAsJson(false);
    } catch (e) {
      toast.error(asJson ? "The JSON does not parse." : String((e as Error).message));
    }
  };

  return (
    <QueryPanel pending={isPending || loadingLibrary} failed={!stored && !missing} retry={refetch}>
      <div className="space-y-4">
        <div className="flex items-start justify-between gap-4">
          <p className="flex items-start gap-2 text-sm text-foreground-300">
            <Info className="mt-0.5 h-4 w-4 shrink-0" />
            <span>
              {stored
                ? `Version ${stored.version}. `
                : `This ${noun} has no governance of its own: save one to narrow who reaches it. `}
              Meeting one alternative is enough; inside one, every condition must hold.
              {noun === "dataset" && " A participant also needs what every catalog above asks for."}
            </span>
          </p>
          <Button
            size="sm"
            variant="ghost"
            className="shrink-0"
            onClick={switchMode}
            disabled={!!problem}
          >
            {asJson ? "Edit on the canvas" : "Edit as JSON"}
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
          <>
            <PolicyBuilder mode="governance" tree={tree} onChange={setTree} templates={templates} />
            <p className="text-sm">
              <span className="text-foreground-300">Result: </span>
              {problem ?? GovernanceDocument.summary(tree)}
            </p>
          </>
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
          <Button onClick={save} disabled={put.isPending || !!problem}>
            Save governance
          </Button>
        </div>

        <GrantsCheck key={stored?.version ?? 0} resourceId={resourceId} />
      </div>
    </QueryPanel>
  );
}

/** What governance grants one participant, with the reasons for what it does not. */
function GrantsCheck({ resourceId }: { resourceId: string }) {
  const [peer, setPeer] = useState<string[]>([]);
  const [result, setResult] = useState<CatalogGovernance | null>(null);
  const [busy, setBusy] = useState(false);
  const options = useOperandSuggestions()("eunomia:participant");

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
