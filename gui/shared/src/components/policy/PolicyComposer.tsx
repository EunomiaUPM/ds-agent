import React, { useEffect, useMemo, useState } from "react";
import { Button } from "@eunomia/ui";
import { Textarea } from "@eunomia/ui";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@eunomia/ui";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@eunomia/ui";
import { JsonViewer } from "@eunomia/ui";
import { ClausesView } from "./ClausesView";
import { OdrlRulesView } from "./OdrlRulesView";
import { ControlPointChips } from "./ControlPointChips";
import { PolicyBuilder } from "./builder/PolicyBuilder";
import { PolicyTreeOps, type PolicyTree } from "./builder/policyTree";
import { PolicyTemplateApi } from "shared/src/data/policyTemplateApi";
import { usePolicyVocabulary } from "shared/src/data/policyVocabulary";
import { usePolicyLibrary } from "shared/src/data/usePolicyLibrary";
import type { ClauseRules, PolicyPart, PolicyPreviewDto } from "shared/src/data/orval/model";

/** What the dialog writes, and the words it uses for it. */
const WORDS = {
  offer: {
    title: "New offer",
    help: "Drag pieces from the library and blocks onto the canvas, nest conditions inside rules and fill in their values.",
    submit: "Add offer",
  },
  clauses: {
    title: "Clauses",
    help: "Every offer below carries these conditions, prohibitions and commitments besides its own.",
    submit: "Save clauses",
  },
} as const;

export interface PolicyComposerProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** What the policy is attached to, shown in the title. */
  targetLabel?: React.ReactNode;
  /** An offer, or the clauses of a catalog. */
  mode?: keyof typeof WORDS;
  /** The clauses to start from. */
  clauses?: ClauseRules;
  /** Receives the parts to compose, in order, the offer's description and the plain ODRL they
   * make; the dialog stays open when it answers `false` or throws, with the reason. */
  onSubmit: (
    parts: PolicyPart[],
    description: string | undefined,
    odrl: PolicyPreviewDto["odrl"],
  ) => Promise<void | boolean> | void;
}

/** Dialog to compose ODRL by dragging library pieces and blocks onto a canvas; the agent flattens
 * it and the preview shows the plain ODRL a consumer will see. */
export function PolicyComposer({
  open,
  onOpenChange,
  targetLabel,
  mode = "offer",
  clauses,
  onSubmit,
}: PolicyComposerProps) {
  const words = WORDS[mode];
  const [tree, setTree] = useState<PolicyTree>(PolicyTreeOps.empty);
  const [description, setDescription] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [preview, setPreview] = useState<PolicyPreviewDto | null>(null);
  const [previewError, setPreviewError] = useState<string | null>(null);

  const [refused, setRefused] = useState<string | null>(null);

  const { templates, pending } = usePolicyLibrary(open);
  const vocabulary = usePolicyVocabulary();
  useEffect(() => {
    setRefused(null);
    if (open && mode === "clauses" && !pending) {
      setTree(PolicyTreeOps.readClauses(clauses, templates));
    }
  }, [open, mode, pending, clauses, templates]);

  const parts = useMemo(() => PolicyTreeOps.parts(tree, mode), [tree, mode]);
  const problem = PolicyTreeOps.problems(tree, mode, vocabulary)[0];

  // The agent flattens the parts; ask again a moment after the last change.
  useEffect(() => {
    if (!open || problem) {
      setPreview(null);
      setPreviewError(null);
      return;
    }
    let current = true;
    const timer = setTimeout(() => {
      PolicyTemplateApi.previewParts(parts)
        .then((p) => current && (setPreview(p), setPreviewError(null)))
        .catch((e: Error) => current && (setPreview(null), setPreviewError(e.message)));
    }, 400);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [open, problem, parts]);

  const submit = async () => {
    if (!preview) return;
    setSubmitting(true);
    setRefused(null);
    try {
      const done = await onSubmit(parts, description.trim() || undefined, preview.odrl);
      if (done === false) return;
      setTree(PolicyTreeOps.empty());
      setDescription("");
      onOpenChange(false);
    } catch (e) {
      setRefused(e instanceof Error ? e.message : String(e));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="flex h-[92vh] max-w-[min(96vw,90rem)] flex-col gap-0 p-0">
        <DialogHeader className="border-b border-line px-6 py-4">
          <DialogTitle>{words.title}</DialogTitle>
          <DialogDescription>
            {targetLabel && <>For {targetLabel}. </>}
            {words.help}
          </DialogDescription>
        </DialogHeader>

        <div className="grid min-h-0 flex-1 grid-cols-1 overflow-hidden xl:grid-cols-[minmax(0,1fr)_24rem]">
          <div className="flex min-h-0 flex-col gap-4 overflow-y-auto px-6 py-5">
            {mode === "offer" && (
              <Textarea
                rows={2}
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                placeholder="What this offer allows, in a sentence consumers will read in your catalog"
                className="resize-none"
              />
            )}
            <PolicyBuilder mode={mode} tree={tree} onChange={setTree} templates={templates} />
          </div>

          <div className="overflow-y-auto border-t border-line bg-surface-2 px-6 py-5 xl:border-l xl:border-t-0">
            <div className="mb-3 flex flex-wrap items-center gap-2">
              <span className="text-xs text-muted-foreground">Meant to apply at</span>
              {preview?.controlPoints.length ? (
                <ControlPointChips points={preview.controlPoints} />
              ) : (
                <span className="text-xs text-muted-foreground">—</span>
              )}
            </div>
            {(refused ?? previewError) && (
              <p className="mb-3 rounded-md border border-danger-500/30 bg-danger-500/10 px-3 py-2 text-xs text-danger-700 dark:text-danger-300">
                {refused ?? previewError}
              </p>
            )}
            <Tabs defaultValue="rules">
              <TabsList>
                <TabsTrigger value="rules">Preview</TabsTrigger>
                <TabsTrigger value="json">ODRL</TabsTrigger>
              </TabsList>
              <TabsContent value="rules" className="pt-4">
                {preview && mode === "clauses" ? (
                  <ClausesView clauses={PolicyTreeOps.clausesOf(preview.odrl)} />
                ) : preview ? (
                  <OdrlRulesView policy={preview.odrl} />
                ) : (
                  <p className="text-sm text-muted-foreground">{problem ?? "Composing…"}</p>
                )}
              </TabsContent>
              <TabsContent value="json" className="pt-4">
                <JsonViewer
                  value={
                    preview && mode === "clauses"
                      ? PolicyTreeOps.clausesOf(preview.odrl)
                      : (preview?.odrl ?? {})
                  }
                />
              </TabsContent>
            </Tabs>
          </div>
        </div>

        <DialogFooter className="flex items-center gap-3 border-t border-line px-6 py-3 sm:justify-between">
          <span className="text-sm text-muted-foreground">{problem ?? previewError}</span>
          <div className="flex gap-2">
            <Button variant="outline" onClick={() => onOpenChange(false)}>
              Cancel
            </Button>
            <Button onClick={submit} disabled={!!problem || !preview} isLoading={submitting}>
              {words.submit}
            </Button>
          </div>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
