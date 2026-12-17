'use client';

import React, { useEffect, useState } from 'react';
import {
  Clock,
  Layers,
  Maximize2,
  Users,
  X,
} from 'lucide-react';
import { withBasePath } from '@/lib/base-path';

/* ──────────────────────────────────────────────────────────────────────────
 * 1. Multi-Level Page Header Badge (<LevelBadge />)
 * ────────────────────────────────────────────────────────────────────────── */
export function LevelBadge({
  level,
  audience,
  time,
}: {
  level: string;
  audience?: string;
  time?: string;
}) {
  return (
    <div className="not-prose mb-6 flex flex-wrap items-center gap-2.5 rounded-xl border border-indigo-500/25 bg-indigo-500/[0.06] px-4 py-2.5 text-xs">
      <span className="inline-flex items-center gap-1.5 rounded-full bg-indigo-500/20 px-2.5 py-0.5 font-mono font-semibold text-indigo-600 dark:text-indigo-300">
        <Layers className="h-3.5 w-3.5" />
        {level}
      </span>
      {audience && (
        <span className="inline-flex items-center gap-1.5 text-muted-foreground">
          <Users className="h-3.5 w-3.5 text-cyan-500" />
          <span>{audience}</span>
        </span>
      )}
      {time && (
        <span className="ml-auto inline-flex items-center gap-1 font-mono text-muted-foreground">
          <Clock className="h-3.5 w-3.5 text-emerald-500" />
          <span>{time}</span>
        </span>
      )}
    </div>
  );
}

/* ──────────────────────────────────────────────────────────────────────────
 * 2. Admin Console Screenshot Frame + Click-to-Zoom Lightbox
 * ────────────────────────────────────────────────────────────────────────── */
export function ConsoleScreenshot({
  src,
  title,
  route,
  caption,
}: {
  src: string;
  title: string;
  route?: string;
  caption?: string;
}) {
  const [zoomed, setZoomed] = useState(false);
  const resolvedSrc = withBasePath(src);

  useEffect(() => {
    if (!zoomed) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setZoomed(false);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [zoomed]);

  return (
    <>
      <figure className="not-prose my-6">
        <div className="overflow-hidden rounded-xl border border-indigo-500/25 bg-[#080b16] shadow-xl">
          <div className="flex items-center justify-between gap-2 border-b border-white/10 bg-[#0d1224] px-3.5 py-2">
            <div className="flex min-w-0 items-center gap-1.5">
              <span className="h-2.5 w-2.5 shrink-0 rounded-full bg-rose-500/80" />
              <span className="h-2.5 w-2.5 shrink-0 rounded-full bg-amber-400/80" />
              <span className="h-2.5 w-2.5 shrink-0 rounded-full bg-emerald-500/80" />
              <span className="ml-1.5 truncate text-xs font-medium text-slate-300">
                {title}
              </span>
            </div>

            <div className="flex shrink-0 items-center gap-2">
              {route && (
                <span className="hidden max-w-[230px] truncate rounded-md border border-white/10 bg-black/40 px-2 py-0.5 font-mono text-[10.5px] text-cyan-300 md:inline-block">
                  {route}
                </span>
              )}

              <button
                type="button"
                onClick={() => setZoomed(true)}
                className="inline-flex shrink-0 items-center gap-1 rounded-md border border-white/10 bg-white/5 px-2 py-0.5 text-[11px] text-slate-300 transition-colors hover:bg-white/15 hover:text-white"
              >
                <Maximize2 className="h-3 w-3" />
                <span>Expand</span>
              </button>
            </div>
          </div>

          <button
            type="button"
            onClick={() => setZoomed(true)}
            className="block w-full cursor-zoom-in bg-[#070913] text-left"
          >
            <img
              src={resolvedSrc}
              alt={title}
              loading="lazy"
              className="w-full object-cover"
            />
          </button>
        </div>

        {caption && (
          <figcaption className="mt-2 text-center text-xs text-muted-foreground">
            {caption}
          </figcaption>
        )}
      </figure>

      {zoomed && (
        <div
          role="dialog"
          aria-modal="true"
          onClick={() => setZoomed(false)}
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/85 p-4 backdrop-blur-sm"
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="relative max-h-[92vh] w-full max-w-6xl overflow-hidden rounded-2xl border border-indigo-500/40 bg-[#080b16] shadow-2xl"
          >
            <div className="flex items-center justify-between border-b border-white/10 bg-[#0d1224] px-4 py-2.5">
              <div className="flex items-center gap-3">
                <span className="text-sm font-semibold text-white">{title}</span>
                {route && (
                  <span className="hidden rounded bg-black/50 px-2 py-0.5 font-mono text-xs text-cyan-300 sm:inline">
                    {route}
                  </span>
                )}
              </div>
              <button
                type="button"
                onClick={() => setZoomed(false)}
                className="rounded-lg border border-white/10 bg-white/10 p-1.5 text-slate-200 hover:bg-white/20"
              >
                <X className="h-4 w-4" />
              </button>
            </div>
            <div className="max-h-[84vh] overflow-auto">
              <img src={resolvedSrc} alt={title} className="w-full" />
            </div>
          </div>
        </div>
      )}
    </>
  );
}

/* ──────────────────────────────────────────────────────────────────────────
 * 3. Architectural & Protocol Flow Diagrams (<FlowDiagram />)
 * ────────────────────────────────────────────────────────────────────────── */
export function FlowDiagram({
  variant,
}: {
  variant:
    | 'dataspace'
    | 'monolith'
    | 'observability'
    | 'dsp-negotiation'
    | 'dataplane-modes'
    | 'jupyter-chain';
}) {
  if (variant === 'dataspace') {
    return (
      <div className="not-prose my-6 rounded-2xl border border-border/80 bg-[#090d1b] p-5 text-slate-100">
        <div className="mb-3 font-mono text-[11px] uppercase tracking-wider text-indigo-300">
          Sovereign Dataspace Topology
        </div>
        <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
          <div className="rounded-xl border border-amber-400/35 bg-amber-500/10 p-4">
            <div className="font-mono text-[11px] text-amber-300">Trust Anchor (:1500)</div>
            <div className="mt-1 font-bold">Heimdall Authority</div>
            <p className="mt-1 text-xs text-slate-300">
              Issues Verifiable Credentials over OID4VCI &amp; anchors Gaia-X participant trust.
            </p>
          </div>
          <div className="rounded-xl border border-cyan-400/35 bg-cyan-500/10 p-4">
            <div className="font-mono text-[11px] text-cyan-300">Consumer Node (:1100)</div>
            <div className="mt-1 font-bold">Consumer DS-Agent</div>
            <p className="mt-1 text-xs text-slate-300">
              Browses peer catalogs, negotiates ODRL contracts, and consumes via local{' '}
              <code>HttpDataProxy</code> or push sink.
            </p>
          </div>
          <div className="rounded-xl border border-indigo-400/45 bg-indigo-500/15 p-4">
            <div className="font-mono text-[11px] text-indigo-300">Provider Node (:1200)</div>
            <div className="mt-1 font-bold">Provider DS-Agent</div>
            <p className="mt-1 text-xs text-slate-300">
              Publishes DCAT 3 datasets, enforces ODRL offers, and relays private REST/Webhook/Kafka
              data without leaking Vault secrets.
            </p>
          </div>
        </div>
      </div>
    );
  }

  if (variant === 'monolith') {
    return (
      <div className="not-prose my-6 rounded-2xl border border-border/80 bg-[#090d1b] p-5 text-slate-100">
        <div className="mb-3 flex items-center justify-between">
          <span className="font-mono text-[11px] uppercase tracking-wider text-indigo-300">
            Single-Binary Monolith Composition (crates/monolith)
          </span>
          <span className="rounded bg-indigo-500/20 px-2 py-0.5 font-mono text-[10px] text-indigo-200">
            In-Process Ports · Zero Network Hop
          </span>
        </div>
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
          <div className="rounded-xl border border-white/10 bg-white/[0.04] p-3.5">
            <div className="font-mono text-xs font-semibold text-indigo-300">Gateway &amp; UI</div>
            <div className="mt-1 text-xs text-slate-300">
              <code>bff</code> + embedded React <code>gui/admin</code> at <code>/admin/</code>
            </div>
          </div>
          <div className="rounded-xl border border-white/10 bg-white/[0.04] p-3.5">
            <div className="font-mono text-xs font-semibold text-cyan-300">DSP Control Plane</div>
            <div className="mt-1 text-xs text-slate-300">
              <code>catalog-agent</code> · <code>negotiation-agent</code> ·{' '}
              <code>transfer-agent</code>
            </div>
          </div>
          <div className="rounded-xl border border-white/10 bg-white/[0.04] p-3.5">
            <div className="font-mono text-xs font-semibold text-emerald-300">Governed Data Plane</div>
            <div className="mt-1 text-xs text-slate-300">
              <code>connector</code> DSL + <code>dataplane</code> HTTP proxy &amp; Kafka workers
            </div>
          </div>
          <div className="rounded-xl border border-white/10 bg-white/[0.04] p-3.5">
            <div className="font-mono text-xs font-semibold text-amber-300">SSI Identity</div>
            <div className="mt-1 text-xs text-slate-300">
              <code>auth</code> · Fafnir wallet · GNAP · OID4VCI/VP · Gaia-X
            </div>
          </div>
          <div className="rounded-xl border border-white/10 bg-white/[0.04] p-3.5">
            <div className="font-mono text-xs font-semibold text-violet-300">Platform &amp; Events</div>
            <div className="mt-1 text-xs text-slate-300">
              <code>keystore</code> (Vault) · <code>ymir-events</code> (SSE/Webhooks) ·{' '}
              <code>ymir-oauth</code>
            </div>
          </div>
          <div className="rounded-xl border border-white/10 bg-white/[0.04] p-3.5">
            <div className="font-mono text-xs font-semibold text-pink-300">Foundation</div>
            <div className="mt-1 text-xs text-slate-300">
              <code>common</code> (RDF/SHACL, anti-SSRF, well-known, TCK) + <code>ymir</code>
            </div>
          </div>
        </div>
      </div>
    );
  }

  if (variant === 'observability') {
    return (
      <div className="not-prose my-6 rounded-2xl border border-border/80 bg-[#090d1b] p-5 text-slate-100">
        <div className="mb-3 font-mono text-[11px] uppercase tracking-wider text-emerald-300">
          OpenTelemetry Observability Pipeline (docker-compose.observability.yaml)
        </div>
        <div className="grid grid-cols-1 items-center gap-3 md:grid-cols-3">
          <div className="rounded-xl border border-indigo-400/35 bg-indigo-500/10 p-4">
            <div className="font-mono text-xs font-bold text-indigo-300">Eunomia Nodes</div>
            <ul className="mt-2 space-y-1 font-mono text-xs text-slate-300">
              <li>• Provider (:1200)</li>
              <li>• Consumer (:1100)</li>
              <li>• Heimdall (:1500)</li>
            </ul>
          </div>
          <div className="rounded-xl border border-cyan-400/35 bg-cyan-500/10 p-4 text-center">
            <div className="font-mono text-xs font-bold text-cyan-300">otel-collector</div>
            <p className="mt-1.5 font-mono text-[11px] text-slate-300">
              gRPC :4317 · HTTP :4318
              <br />
              Prom Exporter :8889
            </p>
          </div>
          <div className="grid grid-cols-2 gap-2">
            <div className="rounded-lg border border-white/10 bg-white/[0.05] p-2.5">
              <div className="font-mono text-xs font-bold text-amber-300">Jaeger</div>
              <div className="font-mono text-[11px] text-slate-400">:16686 (Traces)</div>
            </div>
            <div className="rounded-lg border border-white/10 bg-white/[0.05] p-2.5">
              <div className="font-mono text-xs font-bold text-rose-300">Prometheus</div>
              <div className="font-mono text-[11px] text-slate-400">:9090 (Metrics)</div>
            </div>
            <div className="rounded-lg border border-white/10 bg-white/[0.05] p-2.5">
              <div className="font-mono text-xs font-bold text-cyan-300">Loki</div>
              <div className="font-mono text-[11px] text-slate-400">:3100 (Logs)</div>
            </div>
            <div className="rounded-lg border border-emerald-400/40 bg-emerald-500/15 p-2.5">
              <div className="font-mono text-xs font-bold text-emerald-300">Grafana</div>
              <div className="font-mono text-[11px] text-slate-300">:3000 (agents.json)</div>
            </div>
          </div>
        </div>
      </div>
    );
  }

  if (variant === 'dsp-negotiation') {
    const states = [
      'REQUESTED',
      'OFFERED',
      'ACCEPTED',
      'AGREED',
      'VERIFIED',
      'FINALIZED',
    ];
    return (
      <div className="not-prose my-6 rounded-2xl border border-border/80 bg-[#090d1b] p-5 text-slate-100">
        <div className="mb-3 font-mono text-[11px] uppercase tracking-wider text-violet-300">
          DSP 2025-1 Contract Negotiation State Machine
        </div>
        <div className="flex flex-wrap items-center gap-2">
          {states.map((st, idx) => (
            <React.Fragment key={st}>
              <span
                className={`rounded-lg border px-3 py-1.5 font-mono text-xs font-semibold ${
                  st === 'FINALIZED'
                    ? 'border-emerald-400/50 bg-emerald-500/20 text-emerald-300'
                    : 'border-indigo-400/35 bg-indigo-500/15 text-indigo-200'
                }`}
              >
                {st}
              </span>
              {idx < states.length - 1 && (
                <span className="font-mono text-slate-500">→</span>
              )}
            </React.Fragment>
          ))}
        </div>
      </div>
    );
  }

  if (variant === 'dataplane-modes') {
    return (
      <div className="not-prose my-6 grid grid-cols-1 gap-3 md:grid-cols-3">
        <div className="rounded-xl border border-cyan-500/30 bg-[#090d1b] p-4 text-slate-100">
          <span className="rounded bg-cyan-500/20 px-2 py-0.5 font-mono text-[10px] font-bold text-cyan-300">
            HTTP PULL (INFINITE / FINITE)
          </span>
          <p className="mt-2 text-xs leading-relaxed text-slate-300">
            Consumer calls its local <code>/dataplane/proxy/{'{consumerDpId}'}</code> with its
            capability Bearer token. Provider relays to upstream REST API injecting Vault secrets
            server-side. <code>FINITE</code> auto-completes at stream EOF.
          </p>
        </div>
        <div className="rounded-xl border border-violet-500/30 bg-[#090d1b] p-4 text-slate-100">
          <span className="rounded bg-violet-500/20 px-2 py-0.5 font-mono text-[10px] font-bold text-violet-300">
            HTTP PUSH (WEBHOOK LIFECYCLE)
          </span>
          <p className="mt-2 text-xs leading-relaxed text-slate-300">
            On <code>STARTED</code>, Provider registers a webhook with{' '}
            <code>{'{{__RUNTIME_INGRESS__}}'}</code>. Upstream events verify{' '}
            <code>?ingress_token</code>, strip secrets, and deliver to Consumer{' '}
            <code>DataAddress</code>. Auto-unsubscribes on termination.
          </p>
        </div>
        <div className="rounded-xl border border-emerald-500/30 bg-[#090d1b] p-4 text-slate-100">
          <span className="rounded bg-emerald-500/20 px-2 py-0.5 font-mono text-[10px] font-bold text-emerald-300">
            KAFKA → HTTP PUSH RELAY
          </span>
          <p className="mt-2 text-xs leading-relaxed text-slate-300">
            Supervised <code>KafkaRelayWorker</code> under a 15 s Redis lease streams Kafka records
            to the Consumer HTTP sink with <code>X-Kafka-Topic/Partition/Offset/Key</code> headers
            and zero-duplicate pause/resume continuity.
          </p>
        </div>
      </div>
    );
  }

  return (
    <div className="not-prose my-6 rounded-2xl border border-border/80 bg-[#090d1b] p-5 text-slate-100">
      <div className="mb-3 font-mono text-[11px] uppercase tracking-wider text-emerald-300">
        Jupyter Tutorial: Ten Steps &amp; Four Annexes
      </div>
      <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
        <div className="rounded-xl border border-white/10 bg-white/[0.04] p-3.5">
          <div className="font-mono text-xs font-bold text-cyan-300">Steps 1–4 · Provider Setup</div>
          <ul className="mt-2 space-y-1 font-mono text-xs text-slate-300">
            <li>• 01_onboarding.ipynb</li>
            <li>• 02_catalog.ipynb</li>
            <li>• 03_offers.ipynb</li>
            <li>• 04_connectors.ipynb</li>
          </ul>
        </div>
        <div className="rounded-xl border border-white/10 bg-white/[0.04] p-3.5">
          <div className="font-mono text-xs font-bold text-indigo-300">Steps 5–8 · DSP &amp; Transfers</div>
          <ul className="mt-2 space-y-1 font-mono text-xs text-slate-300">
            <li>• 05_discovery.ipynb</li>
            <li>• 06_negotiation.ipynb</li>
            <li>• 07_pull_transfer.ipynb</li>
            <li>• 08_push_transfer.ipynb</li>
          </ul>
        </div>
        <div className="rounded-xl border border-white/10 bg-white/[0.04] p-3.5">
          <div className="font-mono text-xs font-bold text-emerald-300">Steps 9–10 &amp; Annexes · Policies &amp; Deep-Dives</div>
          <ul className="mt-2 space-y-1 font-mono text-xs text-slate-300">
            <li>• 09_governance.ipynb</li>
            <li>• 10_dataplane_policies.ipynb</li>
            <li>• A1–A4 (RDF, Schemas, Negotiation, Finite PULL)</li>
          </ul>
        </div>
      </div>
    </div>
  );
}
