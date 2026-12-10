import React from "react";
import { ArrowRight, KeyRound, Layers, Server, UserRound } from "lucide-react";
import { cn } from "@eunomia/ui";
import type { AuthenticationConfig, InteractionConfig } from "shared/src/data/orval/model";
import {
  ConnectorTemplateModel as Model,
  type StepSpec,
  type TemplateBody,
} from "./connectorTemplateModel";

const ACCESS: { value: string; label: string }[] = [
  { value: "NO_AUTH", label: "None" },
  { value: "BASIC_AUTH", label: "Basic" },
  { value: "BEARER_TOKEN", label: "Bearer" },
  { value: "API_KEY", label: "API key" },
  { value: "OAUTH2", label: "OAuth 2.0" },
];

const PLACEHOLDER_SPLIT = /(\{\{\s*__.*?__\s*\}\})/g;
const IS_PLACEHOLDER = /^\{\{\s*__.*?__\s*\}\}$/;

/** The route the data takes, back-end to consumer, as four cells; access can be switched in place. */
export function ConnectorDataPath({
  interaction,
  authentication,
  onAuthChange,
  className,
}: {
  interaction: InteractionConfig | unknown;
  authentication: AuthenticationConfig | unknown;
  /** Switches the access type; without it the path is read-only. */
  onAuthChange?: (auth: AuthenticationConfig) => void;
  className?: string;
}) {
  const body = { interaction, authentication, parameters: [] } as unknown as TemplateBody;
  const mode = Model.mode(body);
  const steps = ConnectorDataPath.steps(body);
  const authType = String(Model.auth(body).type ?? "NO_AUTH");
  const accessLabel = ACCESS.find((a) => a.value === authType)?.label ?? authType;

  return (
    <section className={cn("rounded-lg border border-line bg-surface-1 shadow-sm", className)}>
      <div className="flex h-10 items-center gap-2 border-b border-line px-4">
        <span className="text-xs font-semibold text-text">Data path</span>
        <span className="text-2xs text-muted-foreground">
          {mode === "PULL"
            ? "The consumer asks; the dataplane fetches from your back-end."
            : "Your back-end pushes; the dataplane forwards to the consumer."}
        </span>
      </div>
      <div className="grid grid-cols-1 md:grid-cols-[1fr_auto_1fr_auto_1fr_auto_1fr]">
        <ConnectorDataPath.Cell
          step="Source"
          title="Your back-end"
          Icon={Server}
          tone="text-roles-provider"
        >
          {steps.map(([label, spec]) => (
            <div key={label} className="min-w-0">
              <p className="text-2xs text-muted-foreground">{label}</p>
              <ConnectorDataPath.Target spec={spec} />
            </div>
          ))}
        </ConnectorDataPath.Cell>
        <ConnectorDataPath.Arrow />
        <ConnectorDataPath.Cell
          step="Access"
          title={accessLabel}
          Icon={KeyRound}
          tone="text-brand-sky"
        >
          <p className="text-2xs text-muted-foreground">
            How the dataplane signs in to your back-end
          </p>
          {onAuthChange && (
            <div className="flex flex-wrap gap-1" role="radiogroup" aria-label="Access">
              {ACCESS.map((a) => (
                <button
                  key={a.value}
                  type="button"
                  role="radio"
                  aria-checked={a.value === authType}
                  onClick={() => a.value !== authType && onAuthChange(Model.authOfType(a.value))}
                  className={cn(
                    "h-6 rounded-sm border px-1.5 text-2xs transition-colors",
                    a.value === authType
                      ? "border-brand-sky bg-brand-sky/10 font-semibold text-brand-sky"
                      : "border-line text-foreground-300 hover:border-line-strong hover:text-text",
                  )}
                >
                  {a.label}
                </button>
              ))}
            </div>
          )}
        </ConnectorDataPath.Cell>
        <ConnectorDataPath.Arrow />
        <ConnectorDataPath.Cell
          step="Dataplane"
          title="This agent"
          Icon={Layers}
          tone="text-brand-sky"
        >
          <p className="text-2xs text-muted-foreground">
            {mode === "PULL"
              ? "Proxies each consumer request while the transfer runs"
              : "Receives at its ingress and forwards each message"}
          </p>
        </ConnectorDataPath.Cell>
        <ConnectorDataPath.Arrow />
        <ConnectorDataPath.Cell
          step="Consumer"
          title="Peer agent"
          Icon={UserRound}
          tone="text-roles-consumer"
        >
          <p className="text-2xs text-muted-foreground">
            Gets the data through a DSP transfer process
          </p>
        </ConnectorDataPath.Cell>
      </div>
    </section>
  );
}

/** The back-end calls of the template, labelled by their role in the flow. */
ConnectorDataPath.steps = (body: TemplateBody): [string, StepSpec][] => {
  const i = Model.interaction(body);
  if (i.dataAccess) return [["Data access", i.dataAccess]];
  const out: [string, StepSpec][] = [];
  if (i.subscribe) out.push(["Subscribe", i.subscribe]);
  if (i.unsubscribe) out.push(["Unsubscribe", i.unsubscribe]);
  return out;
};

ConnectorDataPath.Cell = function Cell({
  step,
  title,
  Icon,
  tone,
  children,
}: {
  step: string;
  title: string;
  Icon: React.ComponentType<{ className?: string }>;
  tone: string;
  children: React.ReactNode;
}) {
  return (
    <div className="flex min-w-0 flex-col gap-2 px-4 py-3">
      <span
        className={cn(
          "flex items-center gap-1.5 text-2xs font-semibold uppercase tracking-[0.08em]",
          tone,
        )}
      >
        <Icon className="h-3.5 w-3.5" /> {step}
      </span>
      <span className="text-sm font-semibold text-text">{title}</span>
      {children}
    </div>
  );
};

ConnectorDataPath.Arrow = function Arrow() {
  return (
    <div className="hidden items-center text-muted-foreground md:flex" aria-hidden>
      <ArrowRight className="h-4 w-4" />
    </div>
  );
};

/** Where a call goes: method and URL for HTTP, topic for Kafka, with placeholders marked. */
ConnectorDataPath.Target = function Target({ spec }: { spec: StepSpec }) {
  const method = Array.isArray(spec.method) ? spec.method.join(", ") : String(spec.method ?? "");
  const target =
    spec.protocol === "KAFKA"
      ? `topic ${String(spec.topic ?? "")}`
      : String(spec.urlTemplate ?? "");
  return (
    <p className="min-w-0 break-all font-mono text-2xs text-foreground-300">
      {spec.protocol !== "KAFKA" && method && <span className="mr-1.5 text-text">{method}</span>}
      {!target && <span className="text-muted-foreground">Not set</span>}
      {target.split(PLACEHOLDER_SPLIT).map((part, i) =>
        IS_PLACEHOLDER.test(part) ? (
          <span key={i} className="rounded-sm bg-brand-sky/10 px-1 text-brand-sky">
            {part.replace(/\{\{\s*__|__\s*\}\}/g, "")}
          </span>
        ) : (
          <React.Fragment key={i}>{part}</React.Fragment>
        ),
      )}
    </p>
  );
};
