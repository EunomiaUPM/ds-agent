import React, { useMemo, useState } from "react";
import {
  DndContext,
  DragOverlay,
  KeyboardSensor,
  PointerSensor,
  pointerWithin,
  rectIntersection,
  useDndContext,
  useDraggable,
  useDroppable,
  useSensor,
  useSensors,
  type CollisionDetection,
  type DragEndEvent,
  type DragStartEvent,
} from "@dnd-kit/core";
import {
  Ban,
  Braces,
  CheckCircle2,
  ClipboardList,
  Eye,
  GitMerge,
  GripVertical,
  Handshake,
  Library,
  Link2,
  Plus,
  Puzzle,
  ShieldCheck,
  Trash2,
} from "lucide-react";
import { toast } from "sonner";
import { cn } from "@eunomia/ui";
import { Button } from "@eunomia/ui";
import { Badge } from "@eunomia/ui";
import { Input } from "@eunomia/ui";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@eunomia/ui";
import { SegmentedControl } from "@eunomia/ui";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@eunomia/ui";
import { ControlPointChips } from "../ControlPointChips";
import { ControlPointTrack } from "../ControlPointTrack";
import { TemplateParameterFields } from "../TemplateParameterFields";
import { PolicyVocabulary, usePolicyVocabulary } from "shared/src/data/policyVocabulary";
import { PolicyTermSelect } from "../PolicyTermSelect";
import { GovernanceDocument } from "shared/src/data/governanceDocument";
import { useOperandSuggestions } from "shared/src/data/useOperandSuggestions";
import { PolicyTemplateApi } from "shared/src/data/policyTemplateApi";
import type { PolicyTemplateDto, PolicyTemplateKind } from "shared/src/data/orval/model";
import {
  LISTS,
  PolicyTreeOps,
  type AtomicNode,
  type BlockKind,
  type BuilderMode,
  type ClaimNode,
  type ConstraintNode,
  type Dragged,
  type ListKey,
  type LogicalNode,
  type LogicalOp,
  type PolicyTree,
  type RefNode,
  type RuleItem,
  type RuleNode,
  type Zone,
} from "./policyTree";

const LIST_META: Record<
  ListKey,
  { label: string; one: string; Icon: React.ComponentType<{ className?: string }>; tone: string }
> = {
  permission: {
    label: "Permissions",
    one: "Permission",
    Icon: CheckCircle2,
    tone: "text-success-600 dark:text-success-400",
  },
  prohibition: {
    label: "Prohibitions",
    one: "Prohibition",
    Icon: Ban,
    tone: "text-danger-600 dark:text-danger-400",
  },
  obligation: {
    label: "Obligations",
    one: "Obligation",
    Icon: ClipboardList,
    tone: "text-warn-600 dark:text-warn-400",
  },
};

/** The lanes of a governance canvas: every rule of a lane grants its capability. */
const CAPABILITY_LANES = [
  {
    action: GovernanceDocument.SEE,
    label: "See",
    hint: "They find it in the catalog; to anyone else it does not exist (404)",
    empty: "Nobody else: whoever may negotiate it also sees it.",
    Icon: Eye,
  },
  {
    action: GovernanceDocument.NEGOTIATE,
    label: "Negotiate",
    hint: "They may ask for an agreement; who only sees it is refused (403)",
    empty: "Nobody may negotiate it.",
    Icon: Handshake,
  },
];

const LOGICAL_LABEL: Record<LogicalOp, string> = {
  and: "All of",
  or: "Any of",
  xone: "Exactly one of",
  andSequence: "In sequence",
};

const PALETTE_KINDS: { value: PolicyTemplateKind; label: string; hint: string }[] = [
  { value: "policy", label: "Policies", hint: "Whole policies, included as they are" },
  { value: "rule", label: "Rules", hint: "One permission, prohibition or obligation" },
  { value: "constraint", label: "Constraints", hint: "Conditions that go inside rules" },
];

type Library = Map<string, PolicyTemplateDto>;

/** Zones nest, so the smallest zone under the pointer wins; keyboard drags fall back to overlap. */
const innermost: CollisionDetection = (args) => {
  const hits = pointerWithin(args);
  if (hits.length === 0) return rectIntersection(args);
  const area = (id: string | number) => {
    const r = args.droppableRects.get(id);
    return r ? r.width * r.height : Infinity;
  };
  return [...hits].sort((a, b) => area(a.id) - area(b.id));
};

interface BuilderContext {
  mode: BuilderMode;
  tree: PolicyTree;
  library: Library;
  vocabulary: PolicyVocabulary | undefined;
  /** The pieces that fit what the canvas is for. */
  pieces: PolicyTemplateDto[];
  suggestions: ReturnType<typeof useOperandSuggestions>;
  set: (tree: PolicyTree) => void;
}
const Ctx = React.createContext<BuilderContext | null>(null);
const useBuilder = () => React.useContext(Ctx)!;

export interface PolicyBuilderProps {
  mode: BuilderMode;
  tree: PolicyTree;
  onChange: (tree: PolicyTree) => void;
  /** Latest version of every template the user sees. */
  templates: PolicyTemplateDto[];
  /** Template being edited, left out of the palette so it cannot use itself. */
  self?: string;
  /** Override for the agent's vocabulary (used in tests). */
  vocabulary?: PolicyVocabulary;
}

/** Drag library pieces and blank blocks onto the canvas, nest them and fill in their values. */
export function PolicyBuilder({
  mode,
  tree,
  onChange,
  templates,
  self,
  vocabulary: givenVocabulary,
}: PolicyBuilderProps) {
  const library: Library = useMemo(
    () => new Map(templates.map((t) => [PolicyTemplateApi.reference(t), t])),
    [templates],
  );
  const loadedVocabulary = usePolicyVocabulary();
  const vocabulary = givenVocabulary ?? loadedVocabulary;
  const pieces = useMemo(
    () => templates.filter((t) => t.id !== self && PolicyBuilder.fits(t, mode, vocabulary)),
    [templates, self, mode, vocabulary],
  );
  const suggestions = useOperandSuggestions();
  const [dragging, setDragging] = useState<{ label: string } | null>(null);
  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 4 } }),
    useSensor(KeyboardSensor),
  );

  const drop = (dragged: Dragged, zone: Zone) => {
    let base = tree;
    let node: RuleNode | ConstraintNode | undefined;
    if (dragged.source === "library") {
      const template = library.get(dragged.reference);
      if (template) node = PolicyTreeOps.ref(template);
    } else if (dragged.source === "block") {
      node = PolicyTreeOps.block(dragged.block);
    } else {
      const found = PolicyTreeOps.find(tree, dragged.id);
      if (
        !found ||
        (zone.kind === "constraints" && zone.owner && PolicyTreeOps.contains(found, zone.owner))
      )
        return;
      [base, node] = PolicyTreeOps.remove(tree, dragged.id);
    }
    if (!node) return;
    const refused = PolicyTreeOps.refusal(zone, node, { tree: base, mode, vocabulary });
    if (refused) return toast.error(refused);
    onChange(PolicyTreeOps.insert(base, zone, node));
  };

  const onDragStart = (e: DragStartEvent) =>
    setDragging({ label: String(e.active.data.current?.label ?? "") });
  const onDragEnd = (e: DragEndEvent) => {
    setDragging(null);
    const dragged = e.active.data.current?.dragged as Dragged | undefined;
    const zone = e.over?.data.current?.zone as Zone | undefined;
    if (dragged && zone) drop(dragged, zone);
  };

  return (
    <Ctx.Provider value={{ mode, tree, library, vocabulary, pieces, suggestions, set: onChange }}>
      <DndContext
        sensors={sensors}
        collisionDetection={innermost}
        onDragStart={onDragStart}
        onDragEnd={onDragEnd}
        onDragCancel={() => setDragging(null)}
      >
        <div className="grid min-h-0 grid-cols-1 gap-4 lg:grid-cols-[minmax(0,1fr)_18rem]">
          <PolicyBuilder.Canvas />
          <PolicyBuilder.Palette onAdd={drop} />
        </div>
        <DragOverlay dropAnimation={null}>
          {dragging && (
            <div className="rounded-md border border-brand-sky bg-surface-1 px-3 py-2 text-xs text-text shadow-lg">
              {dragging.label}
            </div>
          )}
        </DragOverlay>
      </DndContext>
    </Ctx.Provider>
  );
}

/** Whether a library piece has a place on the canvas. */
PolicyBuilder.fits = (
  template: PolicyTemplateDto,
  mode: BuilderMode,
  vocabulary?: PolicyVocabulary,
): boolean => {
  const kind = PolicyTreeOps.kind(template);
  if (mode === "clauses") {
    const list = PolicyTreeOps.ruleList(template);
    return (
      kind === "constraint" ||
      (kind === "rule" && (list === "prohibition" || list === "obligation"))
    );
  }
  if (mode !== "governance") return true;
  const { leftOperand } = (template.content ?? {}) as { leftOperand?: unknown };
  const measured = PolicyTreeOps.text(leftOperand);
  return kind === "constraint" && !!measured && (vocabulary?.governs(measured) ?? true);
};

/** The blank blocks and the library, each item draggable or added with its + button. */
PolicyBuilder.Palette = function Palette({
  onAdd,
}: {
  onAdd: (dragged: Dragged, zone: Zone) => void;
}) {
  const { mode, tree, vocabulary, pieces: templates } = useBuilder();
  const governance = mode === "governance";
  const clauses = mode === "clauses";
  const [kind, setKind] = useState<PolicyTemplateKind>(
    mode === "constraint" || governance || clauses ? "constraint" : "policy",
  );
  const [search, setSearch] = useState("");
  const shown = templates.filter(
    (t) =>
      PolicyTreeOps.kind(t) === kind &&
      (!search.trim() ||
        `${PolicyTemplateApi.title(t)} ${t.id}`
          .toLowerCase()
          .includes(search.trim().toLowerCase())),
  );
  const firstRule = LISTS.flatMap((l) => tree[l]).find((r): r is RuleNode => r.type === "rule");
  const negotiate: Zone = {
    kind: "lane",
    list: "permission",
    action: GovernanceDocument.NEGOTIATE,
  };
  const conditionZone: Zone | undefined =
    mode === "constraint" || clauses
      ? { kind: "constraints" }
      : firstRule && { kind: "constraints", owner: firstRule.id };
  const quickZone = (dragged: Dragged): Zone | undefined => {
    if (governance) {
      const everyone = GovernanceDocument.rules(tree, GovernanceDocument.NEGOTIATE).find(
        (r) => r.constraints.length === 0,
      );
      const narrows =
        dragged.source === "library" || (dragged.source === "block" && dragged.block === "claim");
      return everyone && narrows ? { kind: "constraints", owner: everyone.id } : negotiate;
    }
    if (dragged.source === "block") {
      if (dragged.block === "commitment") return { kind: "lane", list: "obligation" };
      if (dragged.block === "rule")
        return { kind: "lane", list: clauses ? "prohibition" : "permission" };
      return conditionZone;
    }
    if (dragged.source !== "library") return undefined;
    const t = templates.find((x) => PolicyTemplateApi.reference(x) === dragged.reference);
    const k = PolicyTreeOps.kind(t);
    if (k === "policy") return { kind: "include" };
    if (k === "rule") return { kind: "lane", list: PolicyTreeOps.ruleList(t) ?? "permission" };
    return conditionZone;
  };
  const add = (dragged: Dragged) => {
    const zone = quickZone(dragged);
    if (zone) onAdd(dragged, zone);
    else toast.info("Add a rule first, or drag the condition into one.");
  };

  const hasCommitments = vocabulary ? vocabulary.hasCommitments : true;
  const hasOvc = Boolean(vocabulary?.hasOvc);

  // No groups: conditions inside a rule all hold, and another rule is another way to be allowed.
  const blocks: { block: BlockKind; label: string; hint: string; Icon: typeof Plus }[] = [
    ...(mode === "constraint"
      ? []
      : [
          {
            block: "rule" as const,
            label: governance ? "Alternative" : clauses ? "Prohibition" : "Rule",
            hint: governance
              ? "Another way to be granted it"
              : "Write an action and its conditions",
            Icon: clauses ? Ban : CheckCircle2,
          },
        ]),
    ...(mode === "constraint" || governance || !hasCommitments
      ? []
      : [
          {
            block: "commitment" as const,
            label: "Commitment",
            hint: "Published and signed, not checked",
            Icon: ClipboardList,
          },
        ]),
    ...(governance
      ? []
      : [
          {
            block: "atomic" as const,
            label: "Condition",
            hint: "leftOperand, operator, value",
            Icon: Braces,
          },
        ]),
    ...(mode === "constraint" || !hasOvc
      ? []
      : [
          {
            block: "claim" as const,
            label: "Credential claim",
            hint: "Credential type, JSONPath, value",
            Icon: ShieldCheck,
          },
        ]),
  ];

  return (
    <aside className="flex min-h-0 flex-col overflow-y-auto rounded-lg border border-line bg-surface-1 shadow-sm">
      <section>
        <span className="flex h-10 items-center gap-2 px-3 text-xs font-semibold text-text">
          <Puzzle className="h-4 w-4 text-brand-sky" /> Blocks
        </span>
        <div>
          {blocks.map((b) => (
            <PolicyBuilder.PaletteItem
              key={b.block}
              id={`block:${b.block}`}
              dragged={{ source: "block", block: b.block }}
              label={b.label}
              onAdd={add}
            >
              <span className="flex items-center gap-1.5 text-xs text-text" title={b.hint}>
                <b.Icon className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
                <span className="shrink-0 whitespace-nowrap">{b.label}</span>
                <span className="truncate text-2xs text-muted-foreground">{b.hint}</span>
              </span>
            </PolicyBuilder.PaletteItem>
          ))}
        </div>
      </section>

      <section className="flex min-h-0 flex-col border-t border-line">
        <span className="flex h-10 items-center gap-2 px-3 text-xs font-semibold text-text">
          <Library className="h-4 w-4 text-brand-sky" /> Library
        </span>
        <div className="flex flex-col gap-2 px-3 pb-3">
          {!governance && (
            <SegmentedControl
              value={kind}
              onChange={setKind}
              options={PALETTE_KINDS.filter((k) => !clauses || k.value !== "policy")}
              ariaLabel="Kind of piece"
            />
          )}
          <Input
            placeholder="Search…"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            onClear={() => setSearch("")}
            className="h-8 text-xs"
          />
        </div>
        <div>
          {shown.length === 0 && (
            <p className="border-t border-line px-3 py-3 text-xs text-muted-foreground">
              Nothing of this kind.
            </p>
          )}
          {shown.map((t) => {
            const reference = PolicyTemplateApi.reference(t);
            return (
              <PolicyBuilder.PaletteItem
                key={reference}
                id={`lib:${reference}`}
                dragged={{ source: "library", reference }}
                label={PolicyTemplateApi.title(t)}
                onAdd={add}
              >
                <span
                  className="block truncate text-xs text-text"
                  title={t.description ? PolicyTemplateApi.text(t.description) : undefined}
                >
                  {PolicyTemplateApi.title(t)}
                </span>
                {!governance && <ControlPointChips points={t.controlPoints} className="mt-1" />}
              </PolicyBuilder.PaletteItem>
            );
          })}
        </div>
      </section>
    </aside>
  );
};

/** A draggable palette entry with a + button for those who would rather click. */
PolicyBuilder.PaletteItem = function PaletteItem({
  id,
  dragged,
  label,
  onAdd,
  children,
}: {
  id: string;
  dragged: Dragged;
  label: string;
  onAdd: (dragged: Dragged) => void;
  children: React.ReactNode;
}) {
  const { attributes, listeners, setNodeRef, isDragging } = useDraggable({
    id,
    data: { dragged, label },
  });
  return (
    <div
      ref={setNodeRef}
      {...attributes}
      {...listeners}
      className={cn(
        "group relative flex min-h-9 cursor-grab items-center gap-2 border-t border-line py-1.5 pl-2 pr-9 transition-colors hover:bg-surface-2 active:cursor-grabbing",
        isDragging && "opacity-40",
      )}
    >
      <GripVertical className="h-3.5 w-3.5 shrink-0 text-muted-foreground" aria-hidden />
      <span className="min-w-0 flex-1">{children}</span>
      <button
        type="button"
        aria-label={`Add ${label}`}
        onPointerDown={(e) => e.stopPropagation()}
        onClick={() => onAdd(dragged)}
        className="absolute right-2 top-1/2 -translate-y-1/2 rounded-sm p-1 text-muted-foreground opacity-0 hover:bg-surface-1 hover:text-text focus:opacity-100 group-hover:opacity-100"
      >
        <Plus className="h-3.5 w-3.5" />
      </button>
    </div>
  );
};

/** Canvas of the active builder mode. */
PolicyBuilder.Canvas = function Canvas() {
  const { mode, tree } = useBuilder();
  if (mode === "governance") return <PolicyBuilder.GovernanceCanvas />;
  if (mode === "clauses") return <PolicyBuilder.ClausesCanvas />;
  if (mode === "constraint") {
    return (
      <PolicyBuilder.Zone
        zone={{ kind: "constraints" }}
        empty="Drop the condition this template is: a constraint piece, a condition or a group."
      >
        {tree.constraints.map((c) => (
          <PolicyBuilder.ConstraintCard key={c.id} node={c} />
        ))}
      </PolicyBuilder.Zone>
    );
  }
  const pieces = PolicyTreeOps.refs(tree).flatMap((r) =>
    r.template
      ? [{ title: PolicyTemplateApi.title(r.template), controlPoints: r.template.controlPoints }]
      : [],
  );
  return (
    <div className="space-y-4">
      <div className="overflow-hidden rounded-lg border border-line bg-surface-1 shadow-sm">
        {mode !== "rule" && (
          <PolicyBuilder.Lane
            label="Included"
            hint="Whole policies, added as they are"
            Icon={Library}
            tone="text-foreground-300"
          >
            <PolicyBuilder.Zone zone={{ kind: "include" }} empty="Drop whole policies here.">
              {tree.include.map((r) => (
                <PolicyBuilder.RefCard key={r.id} node={r} />
              ))}
            </PolicyBuilder.Zone>
          </PolicyBuilder.Lane>
        )}
        {LISTS.map((list) => {
          const meta = LIST_META[list];
          return (
            <PolicyBuilder.Lane
              key={list}
              label={meta.label}
              hint={
                list === "permission"
                  ? "Each one is an alternative way to be allowed"
                  : list === "obligation"
                    ? "Commitments: published and signed, not checked"
                    : undefined
              }
              Icon={meta.Icon}
              tone={meta.tone}
            >
              <PolicyBuilder.Zone
                zone={{ kind: "lane", list }}
                empty={`Drop a ${list === "obligation" ? "Commitment" : "Rule"} block or ${/^[aeiou]/i.test(meta.one) ? "an" : "a"} ${meta.one.toLowerCase()} here.`}
              >
                {tree[list].map((r) => (
                  <PolicyBuilder.RuleItemCard key={r.id} node={r} list={list} />
                ))}
              </PolicyBuilder.Zone>
              {mode === "offer" && (
                <PolicyBuilder.Zone
                  zone={{ kind: "joins", list }}
                  compact
                  empty={`Constraint pieces dropped here join every ${meta.one.toLowerCase()}.`}
                >
                  {tree.joins[list].map((r) => (
                    <PolicyBuilder.RefCard key={r.id} node={r} />
                  ))}
                </PolicyBuilder.Zone>
              )}
            </PolicyBuilder.Lane>
          );
        })}
      </div>
      <section className="rounded-lg border border-line bg-surface-1 shadow-sm">
        <div className="flex h-10 items-center gap-2 border-b border-line px-4">
          <span className="text-xs font-semibold text-text">Applies at</span>
          <span className="text-2xs text-muted-foreground">
            Informative: where each piece is meant to act
          </span>
        </div>
        <ControlPointTrack pieces={pieces} className="px-4 py-4" />
      </section>
    </div>
  );
};

/** One lane per capability, whose rules are alternatives: meeting one of them is enough. */
PolicyBuilder.GovernanceCanvas = function GovernanceCanvas() {
  const { tree, set } = useBuilder();
  return (
    <div className="self-start rounded-lg border border-line bg-surface-1 shadow-sm">
      {CAPABILITY_LANES.map(({ action, label, hint, empty, Icon }) => {
        const zone: Zone = { kind: "lane", list: "permission", action };
        const rules = GovernanceDocument.rules(tree, action);
        return (
          <PolicyBuilder.Lane key={action} label={label} hint={hint} Icon={Icon} tone="text-text">
            <PolicyBuilder.Zone zone={zone} empty={empty}>
              {rules.map((rule, i) => (
                <React.Fragment key={rule.id}>
                  {i > 0 && (
                    <p className="text-center text-2xs uppercase text-muted-foreground">or</p>
                  )}
                  <PolicyBuilder.AlternativeCard node={rule} lane={label} />
                </React.Fragment>
              ))}
            </PolicyBuilder.Zone>
            <Button
              size="xs"
              variant="ghost"
              aria-label={`Add an alternative to ${label}`}
              onClick={() => set(PolicyTreeOps.insert(tree, zone, PolicyTreeOps.block("rule")))}
            >
              <Plus /> Alternative
            </Button>
          </PolicyBuilder.Lane>
        );
      })}
    </div>
  );
};

/** A governance rule: who is granted the capability, all its conditions together. */
PolicyBuilder.AlternativeCard = function AlternativeCard({
  node,
  lane,
}: {
  node: RuleNode;
  lane: string;
}) {
  const { tree, vocabulary, pieces, set } = useBuilder();
  const drag = PolicyBuilder.useCardDrag(node, `${lane}: alternative`);
  const addPiece = (piece: PolicyTemplateDto) =>
    set(
      PolicyTreeOps.insert(tree, { kind: "constraints", owner: node.id }, PolicyTreeOps.ref(piece)),
    );
  const addClaim = () =>
    set(
      PolicyTreeOps.insert(
        tree,
        { kind: "constraints", owner: node.id },
        PolicyTreeOps.block("claim"),
      ),
    );
  return (
    <div
      ref={drag.ref}
      style={drag.style}
      className={cn("border border-line bg-surface-2 p-2.5", drag.className)}
    >
      <div className="flex items-center gap-2">
        {drag.handle}
        <span className="text-sm font-medium">
          {node.constraints.length === 0
            ? "Every participant"
            : node.constraints.length === 1
              ? "Whoever meets this"
              : "Whoever meets all of this"}
        </span>
        <span className="ml-auto flex items-center gap-1">
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <Button size="xs" variant="ghost">
                <Plus /> Condition
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
              {pieces.map((piece) => (
                <DropdownMenuItem
                  key={PolicyTemplateApi.reference(piece)}
                  onSelect={() => addPiece(piece)}
                >
                  {PolicyTemplateApi.title(piece)}
                </DropdownMenuItem>
              ))}
              {vocabulary?.hasOvc && (
                <DropdownMenuItem onSelect={addClaim}>Credential claim</DropdownMenuItem>
              )}
            </DropdownMenuContent>
          </DropdownMenu>
          <PolicyBuilder.RemoveButton id={node.id} label="alternative" />
        </span>
      </div>
      <div className="mt-2 pl-7">
        <PolicyBuilder.Zone
          zone={{ kind: "constraints", owner: node.id }}
          compact
          empty="No conditions: drop one here to narrow it."
        >
          {node.constraints.map((c) => (
            <PolicyBuilder.ConstraintCard key={c.id} node={c} list="permission" />
          ))}
        </PolicyBuilder.Zone>
      </div>
    </div>
  );
};

/** Catalog clauses: permission conditions, prohibitions and declarative commitments. */
PolicyBuilder.ClausesCanvas = function ClausesCanvas() {
  const { tree } = useBuilder();
  return (
    <div className="self-start rounded-lg border border-line bg-surface-1 shadow-sm">
      <PolicyBuilder.Lane
        label="Conditions"
        hint="Added to every permission of every offer below"
        Icon={Braces}
        tone="text-text"
      >
        <PolicyBuilder.Zone zone={{ kind: "constraints" }} empty="Drop conditions here.">
          {tree.constraints.map((c) => (
            <PolicyBuilder.ConstraintCard key={c.id} node={c} />
          ))}
        </PolicyBuilder.Zone>
      </PolicyBuilder.Lane>
      <PolicyBuilder.Lane
        label="Prohibitions"
        hint="Added to every offer below"
        Icon={LIST_META.prohibition.Icon}
        tone={LIST_META.prohibition.tone}
      >
        <PolicyBuilder.Zone
          zone={{ kind: "lane", list: "prohibition" }}
          empty="Drop a Prohibition block here."
        >
          {tree.prohibition.map((r) => (
            <PolicyBuilder.RuleItemCard key={r.id} node={r} list="prohibition" />
          ))}
        </PolicyBuilder.Zone>
      </PolicyBuilder.Lane>
      <PolicyBuilder.Lane
        label="Commitments"
        hint="Published and signed on every offer below; not checked"
        Icon={LIST_META.obligation.Icon}
        tone={LIST_META.obligation.tone}
      >
        <PolicyBuilder.Zone
          zone={{ kind: "lane", list: "obligation" }}
          empty="Drop a Commitment block here."
        >
          {tree.obligation.map((r) => (
            <PolicyBuilder.RuleItemCard key={r.id} node={r} list="obligation" />
          ))}
        </PolicyBuilder.Zone>
      </PolicyBuilder.Lane>
    </div>
  );
};

/** One rule list of the canvas: a coloured label cell beside the zone that holds its rules. */
PolicyBuilder.Lane = function Lane({
  label,
  hint,
  Icon,
  tone,
  children,
}: {
  label: string;
  hint?: string;
  Icon: React.ComponentType<{ className?: string }>;
  tone: string;
  children: React.ReactNode;
}) {
  return (
    <section className="grid grid-cols-1 border-b border-line last:border-b-0 md:grid-cols-[11rem_minmax(0,1fr)]">
      <div className="flex flex-col gap-0.5 border-line px-4 py-3 md:border-r">
        <span className={cn("flex items-center gap-1.5 text-xs font-semibold", tone)}>
          <Icon className="h-4 w-4" /> {label}
        </span>
        {hint && <span className="text-2xs text-muted-foreground">{hint}</span>}
      </div>
      <div className="min-w-0 space-y-2 p-2">{children}</div>
    </section>
  );
};

/** Where things are dropped; it lights up green when what is dragged fits, red when it does not. */
PolicyBuilder.Zone = function Zone({
  zone,
  empty,
  compact,
  children,
}: {
  zone: Zone;
  empty: string;
  compact?: boolean;
  children: React.ReactNode;
}) {
  const { mode, tree, library, vocabulary } = useBuilder();
  const id = `zone:${zone.kind}:${"list" in zone ? zone.list : ""}:${"action" in zone ? (zone.action ?? "") : ""}:${"owner" in zone ? (zone.owner ?? "root") : ""}`;
  const { setNodeRef, isOver } = useDroppable({ id, data: { zone } });
  const { active } = useDndContext();
  const dragged = active?.data.current?.dragged as Dragged | undefined;
  const probe =
    dragged?.source === "library"
      ? library.get(dragged.reference) && PolicyTreeOps.ref(library.get(dragged.reference)!)
      : dragged?.source === "block"
        ? PolicyTreeOps.block(dragged.block)
        : dragged?.source === "node"
          ? PolicyTreeOps.find(tree, dragged.id)
          : undefined;
  const baseTree = dragged?.source === "node" ? PolicyTreeOps.remove(tree, dragged.id)[0] : tree;
  const fits = probe && !PolicyTreeOps.refusal(zone, probe, { tree: baseTree, mode, vocabulary });
  const count = React.Children.count(children);

  return (
    <div
      ref={setNodeRef}
      className={cn(
        "space-y-2 rounded-md border border-dashed p-1.5 transition-colors",
        count === 0 || active ? "border-line-strong" : "border-transparent",
        active && fits && "border-brand-sky/50 bg-brand-sky/[0.04]",
        isOver && fits && "border-success-500 bg-success-500/[0.06]",
        isOver && probe && !fits && "border-danger-500/60 bg-danger-500/[0.05]",
      )}
    >
      {children}
      {count === 0 && (
        <p className={cn("px-2 text-xs text-muted-foreground", compact ? "py-1" : "py-2")}>
          {empty}
        </p>
      )}
    </div>
  );
};

/** A handle to drag a card to another zone. */
PolicyBuilder.useCardDrag = (node: RuleNode | ConstraintNode, label: string) => {
  const { attributes, listeners, setNodeRef, isDragging } = useDraggable({
    id: `node:${node.id}`,
    data: { dragged: { source: "node", id: node.id } satisfies Dragged, label },
  });
  const handle = (
    <button
      type="button"
      aria-label={`Move ${label}`}
      className="cursor-grab rounded p-0.5 text-muted-foreground hover:text-foreground-300 active:cursor-grabbing"
      {...attributes}
      {...listeners}
    >
      <GripVertical className="h-4 w-4" />
    </button>
  );
  return {
    ref: setNodeRef,
    style: undefined as React.CSSProperties | undefined,
    className: cn(isDragging && "opacity-40"),
    handle,
  };
};

PolicyBuilder.RemoveButton = function RemoveButton({ id, label }: { id: string; label: string }) {
  const { tree, set } = useBuilder();
  return (
    <Button
      size="icon_sm"
      variant="ghost"
      aria-label={`Remove ${label}`}
      onClick={() => set(PolicyTreeOps.remove(tree, id)[0])}
    >
      <Trash2 />
    </Button>
  );
};

PolicyBuilder.RuleItemCard = function RuleItemCard({
  node,
  list,
}: {
  node: RuleItem;
  list: ListKey;
}) {
  return node.type === "ref" ? (
    <PolicyBuilder.RefCard node={node} />
  ) : (
    <PolicyBuilder.RuleCard node={node} list={list} />
  );
};

/** A rule written here: its action, commitment badge when declarative, and conditions zone. */
PolicyBuilder.RuleCard = function RuleCard({ node, list }: { node: RuleNode; list: ListKey }) {
  const { mode, tree, vocabulary, set } = useBuilder();
  const meta = LIST_META[list];
  const commits = list === "prohibition" || list === "obligation";
  const notChecked = list === "obligation" || PolicyTreeOps.hasDeclarative(node, vocabulary);
  const title = mode === "clauses" && list === "obligation" ? "Commitment" : meta.one;
  const drag = PolicyBuilder.useCardDrag(node, `${title}: ${node.action || "…"}`);
  return (
    <div
      ref={drag.ref}
      style={drag.style}
      className={cn("border border-line bg-surface-2 p-2.5", drag.className)}
    >
      <div className="flex flex-wrap items-center gap-2">
        {drag.handle}
        <meta.Icon className={cn("h-4 w-4 shrink-0", meta.tone)} />
        <span className="text-sm font-medium">{title}</span>
        <PolicyTermSelect
          terms={vocabulary?.actionsFor(commits ? "commitment" : "offer")}
          value={node.action}
          onChange={(action) =>
            set(PolicyTreeOps.update<RuleNode>(tree, node.id, (r) => ({ ...r, action })))
          }
          placeholder="Action"
          className="h-7 w-48 text-xs"
        />
        {notChecked && (
          <Badge
            variant="outline"
            size="xs"
            title="Published and signed as a commitment; not evaluated by the policy engine"
          >
            Not checked
          </Badge>
        )}
        <span className="ml-auto">
          <PolicyBuilder.RemoveButton id={node.id} label="rule" />
        </span>
      </div>
      <div className="mt-2 pl-7">
        <PolicyBuilder.Zone
          zone={{ kind: "constraints", owner: node.id }}
          compact
          empty="Drop conditions here."
        >
          {node.constraints.map((c) => (
            <PolicyBuilder.ConstraintCard key={c.id} node={c} list={list} />
          ))}
        </PolicyBuilder.Zone>
      </div>
    </div>
  );
};

PolicyBuilder.ConstraintCard = function ConstraintCard({
  node,
  list,
}: {
  node: ConstraintNode;
  list?: ListKey;
}) {
  if (node.type === "ref") return <PolicyBuilder.RefCard node={node} />;
  if (node.type === "logical") return <PolicyBuilder.LogicalCard node={node} list={list} />;
  if (node.type === "claim") return <PolicyBuilder.ClaimCard node={node} />;
  return <PolicyBuilder.AtomicCard node={node} list={list} />;
};

/** A group of conditions combined with and, or or exactly one (only for reading legacy templates). */
PolicyBuilder.LogicalCard = function LogicalCard({
  node,
  list,
}: {
  node: LogicalNode;
  list?: ListKey;
}) {
  const { tree, set } = useBuilder();
  const drag = PolicyBuilder.useCardDrag(node, LOGICAL_LABEL[node.op]);
  return (
    <div
      ref={drag.ref}
      style={drag.style}
      className={cn("rounded-lg border border-line bg-surface-2 p-2", drag.className)}
    >
      <div className="flex items-center gap-2">
        {drag.handle}
        <GitMerge className="h-4 w-4 text-muted-foreground" />
        <Select
          value={node.op}
          onValueChange={(op) =>
            set(
              PolicyTreeOps.update<LogicalNode>(tree, node.id, (l) => ({
                ...l,
                op: op as LogicalOp,
              })),
            )
          }
        >
          <SelectTrigger className="h-7 w-36 text-xs">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {(Object.keys(LOGICAL_LABEL) as LogicalOp[]).map((op) => (
              <SelectItem key={op} value={op}>
                {LOGICAL_LABEL[op]}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <span className="ml-auto">
          <PolicyBuilder.RemoveButton id={node.id} label="group" />
        </span>
      </div>
      <div className="mt-2 pl-6">
        <PolicyBuilder.Zone
          zone={{ kind: "constraints", owner: node.id, group: true }}
          compact
          empty="Drop conditions here."
        >
          {node.children.map((c) => (
            <PolicyBuilder.ConstraintCard key={c.id} node={c} list={list} />
          ))}
        </PolicyBuilder.Zone>
      </div>
    </div>
  );
};

/** Derives a safe `$param` identifier from an operand name (e.g. `odrl:spatial` -> `spatial`). */
function suggestParamName(leftOperand: string): string {
  const local = leftOperand.split(/[:/]/).pop() ?? "";
  const cleaned = local.replace(/[^A-Za-z0-9_-]/g, "");
  return /^[A-Za-z]/.test(cleaned) ? cleaned : "value";
}

/** A condition written by hand; operands with profile `values` render a dropdown. */
PolicyBuilder.AtomicCard = function AtomicCard({
  node,
  list,
}: {
  node: AtomicNode;
  list?: ListKey;
}) {
  const { mode, tree, vocabulary, set } = useBuilder();
  const drag = PolicyBuilder.useCardDrag(node, node.leftOperand || "Condition");
  const change = (c: Partial<AtomicNode>) =>
    set(PolicyTreeOps.update<AtomicNode>(tree, node.id, (a) => ({ ...a, ...c })));
  const authoring = PolicyTreeOps.authoring(mode);
  const asked = /^\$[A-Za-z][\w-]*$/.test(node.rightOperand);
  const commits = list === "prohibition" || list === "obligation" || mode === "constraint";
  const measured = vocabulary?.leftOperand(node.leftOperand);
  const choices = measured?.values;
  const operatorFits = (leftOperand: string) =>
    !vocabulary || PolicyVocabulary.knows(vocabulary.operatorsFor(leftOperand), node.operator);

  const onLeftChange = (leftOperand: string) => {
    const nextChoices = vocabulary?.leftOperand(leftOperand)?.values;
    const fitsChoice =
      !nextChoices?.length ||
      asked ||
      !node.rightOperand ||
      nextChoices.some(
        (v) => v.value === node.rightOperand || v.key === PolicyVocabulary.key(node.rightOperand),
      );
    change({
      leftOperand,
      ...(!operatorFits(leftOperand) && { operator: "" }),
      ...(!fitsChoice && { rightOperand: "" }),
    });
  };

  return (
    <div
      ref={drag.ref}
      style={drag.style}
      className={cn(
        "flex flex-wrap items-center gap-1.5 border border-line bg-surface-2 p-1.5 sm:flex-nowrap",
        drag.className,
      )}
    >
      {drag.handle}
      <PolicyTermSelect
        terms={vocabulary?.leftOperandsFor(commits ? "commitment" : "decided")}
        value={node.leftOperand}
        onChange={onLeftChange}
        placeholder="Condition on…"
        className="h-7 w-44 shrink-0 font-mono text-xs"
      />
      <PolicyTermSelect
        terms={vocabulary?.operatorsFor(node.leftOperand)}
        value={node.operator}
        onChange={(operator) => change({ operator })}
        placeholder="Operator"
        operator
        className="h-7 w-36 shrink-0 text-xs"
      />
      {choices?.length && !asked ? (
        <PolicyTermSelect
          terms={choices}
          value={node.rightOperand}
          onChange={(rightOperand) => change({ rightOperand })}
          placeholder="Value"
          ariaLabel="Right operand"
          choice
          className="h-7 min-w-0 flex-1 text-xs"
        />
      ) : (
        <Input
          containerClassName="min-w-0 flex-1"
          className={cn(
            "h-7 text-xs",
            asked && "border-brand-sky/40 bg-brand-sky/[0.04] font-mono text-brand-sky",
          )}
          placeholder={
            authoring
              ? `${PolicyVocabulary.placeholder(measured?.kind)} or $parameter`
              : PolicyVocabulary.placeholder(measured?.kind)
          }
          value={node.rightOperand}
          onChange={(e) => change({ rightOperand: e.target.value })}
        />
      )}
      {measured?.declarative && !list && (
        <Badge variant="outline" size="xs" className="shrink-0">
          Not checked
        </Badge>
      )}
      {authoring && (
        <button
          type="button"
          title={
            asked ? "Switch back to a fixed value" : "Mark value as a template parameter ($name)"
          }
          onClick={() =>
            change({
              rightOperand: asked
                ? node.rightOperand.slice(1)
                : `$${suggestParamName(node.leftOperand)}`,
            })
          }
          className={cn(
            "flex shrink-0 items-center gap-1 rounded px-1.5 py-1 text-2xs font-medium",
            asked ? "bg-brand-sky/15 text-brand-sky" : "text-muted-foreground hover:bg-surface-2",
          )}
        >
          <Link2 className="h-3 w-3" /> {asked ? "asked" : "ask"}
        </button>
      )}
      <PolicyBuilder.RemoveButton id={node.id} label="condition" />
    </div>
  );
};

/** An OVC credential claim condition: credential type, JSONPath, operator and expected value. */
PolicyBuilder.ClaimCard = function ClaimCard({ node }: { node: ClaimNode }) {
  const { mode, tree, vocabulary, suggestions, set } = useBuilder();
  const drag = PolicyBuilder.useCardDrag(node, node.credentialType || "Credential claim");
  const change = (c: Partial<ClaimNode>) =>
    set(PolicyTreeOps.update<ClaimNode>(tree, node.id, (a) => ({ ...a, ...c })));
  const authoring = PolicyTreeOps.authoring(mode);
  const asked = /^\$[A-Za-z][\w-]*$/.test(node.rightOperand);
  const knownTypes = suggestions("eunomia:credentialType");
  const listId = `claim-types-${node.id}`;

  return (
    <div
      ref={drag.ref}
      style={drag.style}
      className={cn(
        "flex flex-wrap items-center gap-1.5 border border-line bg-surface-2 p-1.5",
        drag.className,
      )}
    >
      {drag.handle}
      <Badge variant="outline" size="xs" className="shrink-0">
        Claim
      </Badge>
      <Input
        aria-label="Credential type"
        list={knownTypes.length > 0 ? listId : undefined}
        containerClassName="w-40 shrink-0"
        className="h-7 font-mono text-xs"
        placeholder="gx:LegalParticipant"
        value={node.credentialType}
        onChange={(e) => change({ credentialType: e.target.value })}
      />
      {knownTypes.length > 0 && (
        <datalist id={listId}>
          {knownTypes.map((s) => (
            <option key={s.value} value={s.value}>
              {s.label}
            </option>
          ))}
        </datalist>
      )}
      <Input
        aria-label="Claim path"
        containerClassName="min-w-[11rem] flex-1"
        className="h-7 font-mono text-xs"
        placeholder="$.credentialSubject.field"
        value={node.path}
        onChange={(e) => change({ path: e.target.value })}
      />
      <PolicyTermSelect
        terms={vocabulary?.operators}
        value={node.operator}
        onChange={(operator) => change({ operator })}
        placeholder="Operator"
        ariaLabel="Claim operator"
        operator
        className="h-7 w-32 shrink-0 text-xs"
      />
      <Input
        aria-label="Claim value"
        containerClassName="min-w-[8rem] flex-1"
        className={cn(
          "h-7 text-xs",
          asked && "border-brand-sky/40 bg-brand-sky/[0.04] font-mono text-brand-sky",
        )}
        placeholder={authoring ? "value or $parameter" : "value"}
        value={node.rightOperand}
        onChange={(e) => change({ rightOperand: e.target.value })}
      />
      {authoring && (
        <button
          type="button"
          title={
            asked ? "Switch back to a fixed value" : "Mark value as a template parameter ($name)"
          }
          onClick={() =>
            change({
              rightOperand: asked ? node.rightOperand.slice(1) : `$${suggestParamName(node.path)}`,
            })
          }
          className={cn(
            "flex shrink-0 items-center gap-1 rounded px-1.5 py-1 text-2xs font-medium",
            asked ? "bg-brand-sky/15 text-brand-sky" : "text-muted-foreground hover:bg-surface-2",
          )}
        >
          <Link2 className="h-3 w-3" /> {asked ? "asked" : "ask"}
        </button>
      )}
      <PolicyBuilder.RemoveButton id={node.id} label="credential claim" />
    </div>
  );
};

/** A library piece: its values, and in a template, which of them are asked when it is used. */
PolicyBuilder.RefCard = function RefCard({ node }: { node: RefNode }) {
  const { mode, tree, suggestions, set } = useBuilder();
  const t = node.template;
  const { leftOperand } = (t?.content ?? {}) as { leftOperand?: unknown };
  const known = suggestions(PolicyTreeOps.text(leftOperand));
  const title = t ? PolicyTemplateApi.title(t) : node.reference;
  const drag = PolicyBuilder.useCardDrag(node, title);
  const change = (c: Partial<RefNode>) =>
    set(PolicyTreeOps.update<RefNode>(tree, node.id, (r) => ({ ...r, ...c })));
  const params = Object.entries(t?.parameters ?? {}).filter(([, d]) => !d.ui?.hidden);
  const authoring = PolicyTreeOps.authoring(mode);

  return (
    <div
      ref={drag.ref}
      style={drag.style}
      className={cn(
        "rounded-lg border border-brand-sky/25 bg-brand-sky/[0.03] p-2.5",
        drag.className,
      )}
    >
      <div className="flex items-center gap-2">
        {drag.handle}
        <Puzzle className="h-4 w-4 shrink-0 text-brand-sky" />
        <span className="min-w-0 truncate text-sm font-medium">{title}</span>
        {mode !== "governance" && (
          <>
            <Badge variant="outline" size="xs">
              {PolicyTreeOps.kind(t)}
            </Badge>
            <span className="hidden truncate font-mono text-2xs text-muted-foreground sm:inline">
              {node.reference}
            </span>
          </>
        )}
        <span className="ml-auto">
          <PolicyBuilder.RemoveButton id={node.id} label={title} />
        </span>
      </div>
      {!t && <p className="mt-2 text-xs text-danger-700">Not in the library you see.</p>}
      {params.length > 0 && (
        <div
          className={cn(
            "mt-2 grid grid-cols-1 gap-2.5 pl-7",
            params.length > 1 && "sm:grid-cols-2",
          )}
        >
          {params.map(([name, def]) => {
            const exposedAs = node.exposed[name];
            const asked = exposedAs !== undefined;
            return (
              <div key={name} className="flex flex-col gap-1">
                <span className="flex items-center gap-1.5 text-xs font-medium">
                  {PolicyTemplateApi.text(def.ui?.label) ?? name.slice(1)}
                  <span className="font-mono text-2xs text-muted-foreground">{def.dataType}</span>
                  {authoring && (
                    <button
                      type="button"
                      title={asked ? "Fixed here instead" : "Ask for it when this template is used"}
                      onClick={() => {
                        const exposed = { ...node.exposed };
                        if (asked) delete exposed[name];
                        else exposed[name] = name.slice(1);
                        change({ exposed });
                      }}
                      className={cn(
                        "ml-auto flex items-center gap-1 rounded px-1.5 py-px text-2xs",
                        asked
                          ? "bg-brand-sky/15 text-brand-sky"
                          : "text-muted-foreground hover:bg-surface-2",
                      )}
                    >
                      <Link2 className="h-3 w-3" /> {asked ? "asked" : "ask"}
                    </button>
                  )}
                </span>
                {asked ? (
                  <Input
                    className="h-8 font-mono text-xs"
                    value={exposedAs}
                    onChange={(e) =>
                      change({
                        exposed: { ...node.exposed, [name]: e.target.value.replace(/^\$/, "") },
                      })
                    }
                    title="Name of the parameter of this template"
                  />
                ) : (
                  <TemplateParameterFields.Field
                    def={def}
                    suggestions={known}
                    value={node.values[name]}
                    onChange={(v) => change({ values: { ...node.values, [name]: v } })}
                  />
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
};
