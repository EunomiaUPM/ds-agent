'use client';

import React, { useEffect, useRef, useState } from 'react';
import {
  Check,
  Copy,
  Database,
  ExternalLink,
  FileSignature,
  KeyRound,
  Layers,
  Pause,
  Play,
  Radio,
  ShieldCheck,
  Sparkles,
  Terminal,
  Zap,
} from 'lucide-react';
import { withBasePath } from '@/lib/base-path';

/* ──────────────────────────────────────────────────────────────────────────
 * 1. Top Scroll Progress Bar
 * ────────────────────────────────────────────────────────────────────────── */
export function ScrollProgressBar() {
  const [progress, setProgress] = useState(0);

  useEffect(() => {
    const updateProgress = () => {
      const scrollTop = window.scrollY;
      const docHeight =
        document.documentElement.scrollHeight - window.innerHeight;
      if (docHeight <= 0) {
        setProgress(0);
        return;
      }
      setProgress(Math.min(100, Math.max(0, (scrollTop / docHeight) * 100)));
    };

    updateProgress();
    window.addEventListener('scroll', updateProgress, { passive: true });
    window.addEventListener('resize', updateProgress, { passive: true });
    return () => {
      window.removeEventListener('scroll', updateProgress);
      window.removeEventListener('resize', updateProgress);
    };
  }, []);

  return (
    <div
      aria-hidden="true"
      className="pointer-events-none fixed inset-x-0 top-0 z-50 h-[2.5px] bg-transparent"
    >
      <div
        className="h-full bg-gradient-to-r from-indigo-500 via-cyan-400 to-emerald-400 shadow-[0_0_12px_rgba(99,102,241,0.85)] transition-[width] duration-100 ease-out"
        style={{ width: `${progress}%` }}
      />
    </div>
  );
}

/* ──────────────────────────────────────────────────────────────────────────
 * 2. On-Scroll Reveal Wrapper (IntersectionObserver + Stagger Support)
 * ────────────────────────────────────────────────────────────────────────── */
type RevealDirection = 'up' | 'down' | 'left' | 'right' | 'scale';

export function ScrollReveal({
  children,
  direction = 'up',
  delay = 0,
  className = '',
  threshold = 0.14,
}: {
  children: React.ReactNode;
  direction?: RevealDirection;
  delay?: number;
  className?: string;
  threshold?: number;
}) {
  const ref = useRef<HTMLDivElement | null>(null);
  const [visible, setVisible] = useState(false);

  useEffect(() => {
    const node = ref.current;
    if (!node) return;

    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) {
            setVisible(true);
            observer.unobserve(entry.target);
          }
        }
      },
      { threshold, rootMargin: '0px 0px -48px 0px' },
    );

    observer.observe(node);
    return () => observer.disconnect();
  }, [threshold]);

  const hiddenTransforms: Record<RevealDirection, string> = {
    up: 'translate3d(0, 34px, 0) scale(0.985)',
    down: 'translate3d(0, -34px, 0) scale(0.985)',
    left: 'translate3d(38px, 0, 0) scale(0.985)',
    right: 'translate3d(-38px, 0, 0) scale(0.985)',
    scale: 'translate3d(0, 18px, 0) scale(0.93)',
  };

  return (
    <div
      ref={ref}
      className={`eunomia-reveal ${className}`}
      style={{
        opacity: visible ? 1 : 0,
        transform: visible ? 'translate3d(0, 0, 0) scale(1)' : hiddenTransforms[direction],
        filter: visible ? 'blur(0px)' : 'blur(4px)',
        transitionDelay: `${delay}ms`,
      }}
    >
      {children}
    </div>
  );
}

/* ──────────────────────────────────────────────────────────────────────────
 * 3. Mouse-Tracking Radial Spotlight Card
 * ────────────────────────────────────────────────────────────────────────── */
export function SpotlightCard({
  children,
  className = '',
  accent = 'rgba(99, 102, 241, 0.18)',
}: {
  children: React.ReactNode;
  className?: string;
  accent?: string;
}) {
  const cardRef = useRef<HTMLDivElement | null>(null);
  const [coords, setCoords] = useState({ x: 0, y: 0, active: false });

  const handleMouseMove = (e: React.MouseEvent<HTMLDivElement>) => {
    const rect = cardRef.current?.getBoundingClientRect();
    if (!rect) return;
    setCoords({
      x: e.clientX - rect.left,
      y: e.clientY - rect.top,
      active: true,
    });
  };

  return (
    <div
      ref={cardRef}
      onMouseMove={handleMouseMove}
      onMouseLeave={() => setCoords((prev) => ({ ...prev, active: false }))}
      className={`group relative overflow-hidden rounded-2xl border border-border/70 bg-card/65 backdrop-blur-md transition-all duration-300 hover:-translate-y-1 hover:border-indigo-500/45 hover:shadow-[0_20px_50px_-20px_rgba(79,70,229,0.35)] ${className}`}
    >
      <div
        aria-hidden="true"
        className="pointer-events-none absolute -inset-px rounded-2xl transition-opacity duration-300"
        style={{
          opacity: coords.active ? 1 : 0,
          background: `radial-gradient(420px circle at ${coords.x}px ${coords.y}px, ${accent}, transparent 65%)`,
        }}
      />
      <div className="relative z-10 h-full">{children}</div>
    </div>
  );
}

/* ──────────────────────────────────────────────────────────────────────────
 * 4. Animated Eased Metric Counter (Triggers on Scroll)
 * ────────────────────────────────────────────────────────────────────────── */
export function AnimatedCounter({
  target,
  prefix = '',
  suffix = '',
  duration = 1400,
}: {
  target: number;
  prefix?: string;
  suffix?: string;
  duration?: number;
}) {
  const ref = useRef<HTMLSpanElement | null>(null);
  const [value, setValue] = useState(0);
  const [started, setStarted] = useState(false);

  useEffect(() => {
    const node = ref.current;
    if (!node) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries[0]?.isIntersecting) {
          setStarted(true);
          observer.disconnect();
        }
      },
      { threshold: 0.3 },
    );
    observer.observe(node);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    if (!started) return;
    let rafId = 0;
    const startTime = performance.now();

    const step = (now: number) => {
      const elapsed = Math.min(1, (now - startTime) / duration);
      const eased = 1 - Math.pow(1 - elapsed, 3);
      setValue(Math.round(eased * target));
      if (elapsed < 1) {
        rafId = requestAnimationFrame(step);
      }
    };

    rafId = requestAnimationFrame(step);
    return () => cancelAnimationFrame(rafId);
  }, [started, target, duration]);

  return (
    <span ref={ref} className="tabular-nums">
      {prefix}
      {value}
      {suffix}
    </span>
  );
}

/* ──────────────────────────────────────────────────────────────────────────
 * 5. Scroll-Driven 3D Perspective Admin Console Showcase
 * ────────────────────────────────────────────────────────────────────────── */
interface ConsoleTab {
  id: string;
  label: string;
  route: string;
  badge: string;
  image: string;
  caption: string;
  icon: React.ReactNode;
}

const CONSOLE_TABS: ConsoleTab[] = [
  {
    id: 'catalog',
    label: 'My Catalog',
    route: 'http://localhost:1200/admin/my-catalog',
    badge: 'DCAT 3 · DCAT-AP 3.0.1',
    image: '/screenshots/06-my-catalog.png',
    caption:
      'Publish DCAT 3 datasets, bind HTTP/Kafka connector instances, attach ODRL offers, and validate SHACL shapes with the built-in Catalog Doctor.',
    icon: <Database className="h-3.5 w-3.5" />,
  },
  {
    id: 'connector',
    label: 'Connector DSL',
    route: 'http://localhost:1200/admin/my-catalog/connectors/edaccit-arcgis-pull',
    badge: 'Zero-Leak Proxy',
    image: '/screenshots/09b-connector-detail.png',
    caption:
      'Declarative HTTP Pull, HTTP Push webhook, and Kafka relay blueprints injecting Vault secrets server-side via {{__RUNTIME_SECRET__}}.',
    icon: <Zap className="h-3.5 w-3.5" />,
  },
  {
    id: 'policies',
    label: 'Policy Library',
    route: 'http://localhost:1200/admin/my-catalog/policies',
    badge: 'W3C ODRL 2.2',
    image: '/screenshots/08-policies.png',
    caption:
      'Compose reusable constraints, duties, and permissions—spatial regions, purpose limitation, expiration windows, and transfer caps.',
    icon: <FileSignature className="h-3.5 w-3.5" />,
  },
  {
    id: 'schemas',
    label: 'Data Schemas',
    route: 'http://localhost:1200/admin/my-catalog/schemas',
    badge: 'JSON Schema',
    image: '/screenshots/07b-schema-detail.png',
    caption:
      'Infer JSON Schemas automatically from sample payloads, host immutable SHA-256 versioned URLs, and project dct:conformsTo into DCAT-AP.',
    icon: <Layers className="h-3.5 w-3.5" />,
  },
  {
    id: 'config',
    label: 'Keystore & Config',
    route: 'http://localhost:1200/admin/keystore/config',
    badge: 'Vault · Live Settings',
    image: '/screenshots/14c-keystore-config.png',
    caption:
      'Inspect the effective configuration across all 6 monolith modules and manage versioned parameters, write-only Vault secrets, and X.509 identity certificates.',
    icon: <KeyRound className="h-3.5 w-3.5" />,
  },
  {
    id: 'events',
    label: 'Events & Webhooks',
    route: 'http://localhost:1200/admin/events/subscriptions',
    badge: 'SSE · HMAC-SHA256',
    image: '/screenshots/15b-events-webhooks.png',
    caption:
      'Transactional outbox event bus with live browser SSE stream, HMAC-signed webhook subscriptions, automatic retries, and Dead Letter Queue replay.',
    icon: <Radio className="h-3.5 w-3.5" />,
  },
];

export function ScrollTiltConsoleShowcase() {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [activeIndex, setActiveIndex] = useState(0);
  const [autoPlay, setAutoPlay] = useState(true);
  const [tilt, setTilt] = useState(11);
  const [scale, setScale] = useState(0.95);

  useEffect(() => {
    const updateScrollTransform = () => {
      const el = containerRef.current;
      if (!el) return;
      const rect = el.getBoundingClientRect();
      const vh = window.innerHeight || 900;
      // Smoothly flatten tilt from 11deg -> 0deg as top moves from 85% vh -> 22% vh
      const raw = (rect.top - vh * 0.22) / (vh * 0.63);
      const clamped = Math.min(1, Math.max(0, raw));
      setTilt(clamped * 11);
      setScale(1 - clamped * 0.055);
    };

    updateScrollTransform();
    window.addEventListener('scroll', updateScrollTransform, { passive: true });
    window.addEventListener('resize', updateScrollTransform, { passive: true });
    return () => {
      window.removeEventListener('scroll', updateScrollTransform);
      window.removeEventListener('resize', updateScrollTransform);
    };
  }, []);

  useEffect(() => {
    if (!autoPlay) return;
    const timer = window.setInterval(() => {
      setActiveIndex((prev) => (prev + 1) % CONSOLE_TABS.length);
    }, 4800);
    return () => window.clearInterval(timer);
  }, [autoPlay]);

  const current = CONSOLE_TABS[activeIndex];

  return (
    <div ref={containerRef} className="w-full max-w-6xl">
      {/* Interactive Tab Selector */}
      <div className="mb-5 flex flex-wrap items-center justify-center gap-2">
        {CONSOLE_TABS.map((tab, idx) => {
          const isActive = idx === activeIndex;
          return (
            <button
              key={tab.id}
              type="button"
              onClick={() => {
                setActiveIndex(idx);
                setAutoPlay(false);
              }}
              className={`inline-flex items-center gap-2 rounded-full border px-3.5 py-1.5 text-xs font-medium transition-all ${
                isActive
                  ? 'border-indigo-500/60 bg-indigo-500/15 text-indigo-600 shadow-[0_0_20px_rgba(99,102,241,0.25)] dark:text-indigo-300'
                  : 'border-border/70 bg-card/60 text-muted-foreground hover:border-indigo-500/30 hover:text-foreground'
              }`}
            >
              {tab.icon}
              <span>{tab.label}</span>
            </button>
          );
        })}
        <button
          type="button"
          onClick={() => setAutoPlay((p) => !p)}
          title={autoPlay ? 'Pause auto-tour' : 'Resume auto-tour'}
          className="inline-flex h-7 w-7 items-center justify-center rounded-full border border-border/70 bg-card/60 text-muted-foreground transition-colors hover:text-foreground"
        >
          {autoPlay ? <Pause className="h-3 w-3" /> : <Play className="h-3 w-3" />}
        </button>
      </div>

      {/* 3D Scroll-Tilted Browser Frame */}
      <div style={{ perspective: '1400px' }}>
        <div
          className="relative rounded-2xl border border-indigo-500/30 bg-[#080b16] p-1.5 shadow-[0_32px_90px_-20px_rgba(79,70,229,0.42)] transition-transform duration-200 ease-out"
          style={{
            transform: `rotateX(${tilt.toFixed(2)}deg) scale(${scale.toFixed(3)})`,
            transformOrigin: 'center top',
          }}
        >
          {/* Ambient glow halo */}
          <div
            aria-hidden="true"
            className="pointer-events-none absolute -inset-1 -z-10 rounded-3xl bg-gradient-to-r from-indigo-500/25 via-cyan-400/20 to-violet-500/25 blur-xl"
          />

          {/* Browser Chrome Header */}
          <div className="flex flex-wrap items-center justify-between gap-2 rounded-t-xl border-b border-white/10 bg-[#0d1122] px-4 py-2.5">
            <div className="flex items-center gap-2">
              <span className="h-3 w-3 rounded-full bg-rose-500/80" />
              <span className="h-3 w-3 rounded-full bg-amber-400/80" />
              <span className="h-3 w-3 rounded-full bg-emerald-500/80" />
              <span className="ml-2 hidden text-xs font-medium text-slate-400 sm:inline">
                Embedded Admin Console
              </span>
            </div>

            <div className="flex items-center gap-2 rounded-lg border border-white/10 bg-black/40 px-3 py-1 font-mono text-[11px] text-slate-300">
              <span className="h-1.5 w-1.5 rounded-full bg-emerald-400" />
              <span className="max-w-[260px] truncate sm:max-w-[440px]">
                {current.route}
              </span>
            </div>

            <span className="rounded-md border border-indigo-400/30 bg-indigo-500/15 px-2.5 py-0.5 font-mono text-[11px] font-medium text-indigo-300">
              {current.badge}
            </span>
          </div>

          {/* Screenshot Viewport */}
          <div className="relative aspect-[16/10] w-full overflow-hidden rounded-b-xl bg-[#070913]">
            {CONSOLE_TABS.map((tab, idx) => (
              <img
                key={tab.id}
                src={withBasePath(tab.image)}
                alt={`${tab.label} in Eunomia DS-Agent Admin Console`}
                loading={idx === 0 ? 'eager' : 'lazy'}
                className={`absolute inset-0 h-full w-full object-cover object-top transition-all duration-500 ${
                  idx === activeIndex
                    ? 'scale-100 opacity-100'
                    : 'pointer-events-none scale-[1.015] opacity-0'
                }`}
              />
            ))}
          </div>
        </div>
      </div>

      {/* Caption Bar */}
      <p className="mx-auto mt-4 max-w-3xl text-center text-sm text-muted-foreground">
        {current.caption}
      </p>
    </div>
  );
}

/* ──────────────────────────────────────────────────────────────────────────
 * 6. Interactive 4-Stage Dataspace Protocol Packet Flow
 * ────────────────────────────────────────────────────────────────────────── */
interface ProtocolStage {
  step: string;
  title: string;
  protocol: string;
  summary: string;
  endpoint: string;
  snippet: string;
  activeBeam: 'authority' | 'catalog' | 'negotiation' | 'dataplane';
}

const PROTOCOL_STAGES: ProtocolStage[] = [
  {
    step: '01',
    title: 'Trust & SSI Onboarding',
    protocol: 'OID4VCI · GNAP · OID4VP · Gaia-X',
    summary:
      'Heimdall issues Verifiable Credentials into each participant’s Fafnir wallet (or agents self-attest Gaia-X LegalPerson VCs). Consumer and Provider mutually authenticate over GNAP + OID4VP.',
    endpoint: 'POST /api/v1/peer-connection/connect',
    snippet: `{
  "id": "did:web:provider.dataspace.eu",
  "nick": "provider",
  "url": "https://provider.dataspace.eu/api/v1/gate/access",
  "actions": ["talk"],
  "visibility": "Public",
  "auto": true
}`,
    activeBeam: 'authority',
  },
  {
    step: '02',
    title: 'Federated Catalog Discovery',
    protocol: 'DSP 2025-1 Catalog · W3C DCAT 3 · DCAT-AP 3.0.1',
    summary:
      'The Consumer queries the Provider’s live DSP Catalog over JSON-LD, inspecting datasets, distributions (http+pull / http+push), hosted JSON Schemas, and attached ODRL Offers.',
    endpoint: 'POST /dsp/current/catalog/rpc/setup-catalog-request',
    snippet: `{
  "@context": "https://w3id.org/eunomia/v1/context.jsonld",
  "@type": "RpcCatalogRequestMessage",
  "associatedAgentPeer": "did:web:provider.dataspace.eu",
  "noCache": true
}`,
    activeBeam: 'catalog',
  },
  {
    step: '03',
    title: 'ODRL Contract Negotiation',
    protocol: 'DSP 2025-1 Contract Negotiation · ODRL 2.2',
    summary:
      'Both agents drive the canonical DSP state machine (REQUESTED → OFFERED → ACCEPTED → AGREED → VERIFIED → FINALIZED) until an immutable, cryptographically correlated ODRL Agreement is stored.',
    endpoint: 'POST /dsp/current/negotiations/rpc/setup-request-init',
    snippet: `{
  "@context": "https://w3id.org/eunomia/v1/context.jsonld",
  "@type": "RpcNegotiationRequestInitMessage",
  "associatedAgentPeer": "did:web:provider.dataspace.eu",
  "providerAddress": "https://provider.dataspace.eu/dsp/current",
  "offer": { "@type": "Offer", "permission": [{ "action": "use" }] }
}`,
    activeBeam: 'negotiation',
  },
  {
    step: '04',
    title: 'Governed Zero-Leak Transfer',
    protocol: 'HTTP Pull · HTTP Push Webhook · Kafka Relay',
    summary:
      'Data flows through per-transfer capability-gated proxies (/dataplane/proxy/{id}) or supervised Kafka relay workers. Vault secrets stay strictly inside the Provider; suspension and termination revoke access immediately.',
    endpoint: 'GET /dataplane/proxy/{consumerDataplaneId}',
    snippet: `curl -H "Authorization: Bearer $CAPABILITY_TOKEN" \\
  "http://localhost:1100/dataplane/proxy/$CONSUMER_DP_ID?f=geojson"

# Upstream API keys & webhook tokens injected server-side via:
# {{__RUNTIME_SECRET_{/edaccit/arcgis-token}__}}`,
    activeBeam: 'dataplane',
  },
];

export function InteractiveProtocolFlow() {
  const [stageIdx, setStageIdx] = useState(0);
  const [paused, setPaused] = useState(false);

  useEffect(() => {
    if (paused) return;
    const id = window.setInterval(() => {
      setStageIdx((prev) => (prev + 1) % PROTOCOL_STAGES.length);
    }, 5200);
    return () => window.clearInterval(id);
  }, [paused]);

  const stage = PROTOCOL_STAGES[stageIdx];

  return (
    <div
      onMouseEnter={() => setPaused(true)}
      onMouseLeave={() => setPaused(false)}
      className="w-full max-w-6xl rounded-3xl border border-border/70 bg-card/60 p-6 shadow-xl backdrop-blur-md md:p-8"
    >
      {/* Visual Topology SVG */}
      <div className="relative mb-8 overflow-hidden rounded-2xl border border-indigo-500/20 bg-[#080b16] p-5 text-slate-100">
        <div className="grid grid-cols-1 items-center gap-4 md:grid-cols-4">
          {/* Node 1: Heimdall Authority */}
          <div
            className={`relative rounded-xl border p-4 transition-all duration-300 ${
              stage.activeBeam === 'authority'
                ? 'border-amber-400/70 bg-amber-500/10 shadow-[0_0_30px_rgba(251,191,36,0.2)]'
                : 'border-white/10 bg-white/[0.03]'
            }`}
          >
            <div className="flex items-center justify-between">
              <span className="font-mono text-[10px] uppercase tracking-wider text-amber-300">
                Trust Anchor · :1500
              </span>
              <ShieldCheck className="h-4 w-4 text-amber-400" />
            </div>
            <div className="mt-1.5 font-semibold text-white">Heimdall Authority</div>
            <div className="mt-1 text-xs text-slate-400">
              OID4VCI Issuer & Gaia-X Trust Registry
            </div>
          </div>

          {/* Node 2: Consumer DS-Agent */}
          <div
            className={`relative rounded-xl border p-4 transition-all duration-300 ${
              stage.activeBeam !== 'authority'
                ? 'border-cyan-400/70 bg-cyan-500/10 shadow-[0_0_30px_rgba(34,211,238,0.18)]'
                : 'border-indigo-400/50 bg-indigo-500/10'
            }`}
          >
            <div className="flex items-center justify-between">
              <span className="font-mono text-[10px] uppercase tracking-wider text-cyan-300">
                Consumer · :1100
              </span>
              <span className="relative flex h-2.5 w-2.5">
                <span className="animate-pulse-ring absolute inline-flex h-full w-full rounded-full bg-cyan-400" />
                <span className="relative inline-flex h-2.5 w-2.5 rounded-full bg-cyan-400" />
              </span>
            </div>
            <div className="mt-1.5 font-semibold text-white">Consumer DS-Agent</div>
            <div className="mt-1 text-xs text-slate-400">
              Fafnir Wallet · DSP Control · Local Proxy
            </div>
          </div>

          {/* Node 3: Provider DS-Agent */}
          <div className="relative rounded-xl border border-indigo-400/70 bg-indigo-500/15 p-4 shadow-[0_0_32px_rgba(99,102,241,0.24)]">
            <div className="flex items-center justify-between">
              <span className="font-mono text-[10px] uppercase tracking-wider text-indigo-300">
                Provider · :1200
              </span>
              <span className="relative flex h-2.5 w-2.5">
                <span className="animate-pulse-ring absolute inline-flex h-full w-full rounded-full bg-emerald-400" />
                <span className="relative inline-flex h-2.5 w-2.5 rounded-full bg-emerald-400" />
              </span>
            </div>
            <div className="mt-1.5 font-semibold text-white">Provider DS-Agent</div>
            <div className="mt-1 text-xs text-slate-400">
              DCAT Catalog · ODRL · Vault Keystore
            </div>
          </div>

          {/* Node 4: Private Backends */}
          <div
            className={`relative rounded-xl border p-4 transition-all duration-300 ${
              stage.activeBeam === 'dataplane'
                ? 'border-emerald-400/70 bg-emerald-500/10 shadow-[0_0_30px_rgba(52,211,153,0.2)]'
                : 'border-white/10 bg-white/[0.03]'
            }`}
          >
            <div className="flex items-center justify-between">
              <span className="font-mono text-[10px] uppercase tracking-wider text-emerald-300">
                Private Backend
              </span>
              <Database className="h-4 w-4 text-emerald-400" />
            </div>
            <div className="mt-1.5 font-semibold text-white">REST · Webhooks · Kafka</div>
            <div className="mt-1 text-xs text-slate-400">
              Credentials isolated behind Provider proxy
            </div>
          </div>
        </div>

        {/* Animated SVG Packet Stream Bar */}
        <div className="mt-5 hidden md:block">
          <svg
            viewBox="0 0 1000 36"
            className="h-9 w-full overflow-visible"
            aria-hidden="true"
          >
            <line
              x1="40"
              y1="18"
              x2="960"
              y2="18"
              stroke="rgba(148,163,184,0.18)"
              strokeWidth="2"
            />
            {stage.activeBeam === 'authority' && (
              <line
                x1="110"
                y1="18"
                x2="630"
                y2="18"
                stroke="#fbbf24"
                strokeWidth="3"
                className="animate-dash-flow"
              />
            )}
            {stage.activeBeam === 'catalog' && (
              <line
                x1="370"
                y1="18"
                x2="630"
                y2="18"
                stroke="#38bdf8"
                strokeWidth="3"
                className="animate-dash-flow"
              />
            )}
            {stage.activeBeam === 'negotiation' && (
              <line
                x1="370"
                y1="18"
                x2="630"
                y2="18"
                stroke="#a78bfa"
                strokeWidth="3"
                className="animate-dash-flow"
              />
            )}
            {stage.activeBeam === 'dataplane' && (
              <line
                x1="370"
                y1="18"
                x2="890"
                y2="18"
                stroke="#34d399"
                strokeWidth="3"
                className="animate-dash-flow"
              />
            )}
            <circle cx="120" cy="18" r="5" fill="#fbbf24" />
            <circle cx="375" cy="18" r="5" fill="#38bdf8" />
            <circle cx="625" cy="18" r="5" fill="#818cf8" />
            <circle cx="885" cy="18" r="5" fill="#34d399" />
          </svg>
        </div>
      </div>

      {/* 4 Clickable Stage Selectors + Live Payload Split */}
      <div className="grid grid-cols-1 gap-6 lg:grid-cols-12">
        <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:col-span-5 lg:grid-cols-1">
          {PROTOCOL_STAGES.map((item, idx) => {
            const active = idx === stageIdx;
            return (
              <button
                key={item.step}
                type="button"
                onClick={() => setStageIdx(idx)}
                className={`flex flex-col rounded-xl border p-4 text-left transition-all ${
                  active
                    ? 'border-indigo-500/60 bg-indigo-500/10 shadow-sm'
                    : 'border-border/60 bg-background/50 hover:border-indigo-500/30'
                }`}
              >
                <div className="flex items-center justify-between">
                  <span className="font-mono text-xs font-bold text-indigo-500 dark:text-indigo-400">
                    STEP {item.step}
                  </span>
                  <span className="font-mono text-[10px] text-muted-foreground">
                    {item.protocol.split(' · ')[0]}
                  </span>
                </div>
                <span className="mt-1 font-semibold text-foreground">
                  {item.title}
                </span>
              </button>
            );
          })}
        </div>

        <div className="flex flex-col justify-between rounded-2xl border border-border/70 bg-[#0b0f1e] p-5 text-slate-200 lg:col-span-7">
          <div>
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="rounded-full border border-indigo-400/30 bg-indigo-500/15 px-3 py-0.5 font-mono text-xs text-indigo-300">
                {stage.protocol}
              </span>
              <span className="font-mono text-xs text-emerald-400">
                {stage.endpoint}
              </span>
            </div>
            <p className="mt-3 text-sm leading-relaxed text-slate-300">
              {stage.summary}
            </p>
          </div>

          <pre className="mt-4 overflow-x-auto rounded-xl border border-white/10 bg-black/50 p-4 font-mono text-xs leading-relaxed text-cyan-200">
            <code>{stage.snippet}</code>
          </pre>
        </div>
      </div>
    </div>
  );
}

/* ──────────────────────────────────────────────────────────────────────────
 * 7. Interactive Multi-Mode Quickstart Terminal
 * ────────────────────────────────────────────────────────────────────────── */
interface TerminalMode {
  id: string;
  label: string;
  subtitle: string;
  commands: string;
  output: string[];
}

const TERMINAL_MODES: TerminalMode[] = [
  {
    id: 'playground',
    label: '15-min Playground',
    subtitle: 'Self-contained Provider + Consumer + Mock Backend (zero external SSI needed)',
    commands: `task examples:up
task examples:pull
task examples:push`,
    output: [
      '[OK] Provider (:1200), Consumer (:1100) & Mock Backend (:18080) healthy',
      '[OK] Linked Fafnir wallets & self-attested Gaia-X LegalPerson VCs',
      '[OK] HTTP PULL: 3 GeoJSON features received via Consumer proxy (zero secret leak)',
      '[OK] HTTP PUSH: ESG webhook delivered & auto-unsubscribed on termination',
    ],
  },
  {
    id: 'mini',
    label: 'Published Images (Mini)',
    subtitle: 'Run pre-built Quay / GHCR containers with Postgres, Redis & Fafnir Wallet',
    commands: `./scripts/run/run-mini.sh all
# Provider Admin UI -> http://localhost:1200/admin/
# Consumer Admin UI -> http://localhost:1100/admin/`,
    output: [
      'Levantando provider (mini) -> quay.io/eunomia_upm/ds-agent:0.4.0',
      'provider listo: http://localhost:1200/admin/',
      'consumer listo: http://localhost:1100/admin/',
    ],
  },
  {
    id: 'source',
    label: 'From Rust Source',
    subtitle: 'Local cargo-watch hot reload + Vite React console + Docker infra',
    commands: `task deployment:dev:provider
task env:populate:mates && task env:populate`,
    output: [
      'DB ready (Postgres :1400) · Redis ready (:6379) · fafnir-wallet ready (:7002)',
      'Running setup -> Vault secrets seeded & SeaORM migrations applied',
      'Serving HTTP (:1200) & gRPC (:1201) with embedded Admin Console',
    ],
  },
  {
    id: 'otel',
    label: 'With Observability',
    subtitle: 'OpenTelemetry Collector + Jaeger + Prometheus + Loki + Grafana',
    commands: `docker compose -f deployment/dev/docker-compose.observability.yaml up -d
OTEL_EXPORTER_OTLP_ENDPOINT=http://localhost:4317 task deployment:dev:provider`,
    output: [
      'OTLP gRPC :4317 · Jaeger UI :16686 · Prometheus :9090 · Grafana :3000',
      'Exporting spans & metrics with participant=provider resource attribute',
    ],
  },
  {
    id: 'jupyter',
    label: 'Jupyter Notebooks',
    subtitle: '10 interactive Python notebooks covering Management API, DSP RPC & Dataplane',
    commands: `./static/tutorial/run.sh`,
    output: [
      'Virtual environment activated & requirements installed (jupyterlab 4.2)',
      'JupyterLab running at http://localhost:8888/lab — 10 notebooks ready',
    ],
  },
];

export function InteractiveQuickstartTerminal() {
  const [modeIdx, setModeIdx] = useState(0);
  const [copied, setCopied] = useState(false);

  const current = TERMINAL_MODES[modeIdx];

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(current.commands);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      // Ignore clipboard permission errors
    }
  };

  return (
    <div className="w-full max-w-4xl">
      <div className="overflow-hidden rounded-2xl border border-indigo-500/25 bg-[#090d1a] shadow-[0_24px_70px_-20px_rgba(79,70,229,0.38)]">
        {/* Terminal Header + Mode Tabs */}
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-white/10 bg-[#0f1428] px-4 py-3">
          <div className="flex items-center gap-2">
            <span className="h-3 w-3 rounded-full bg-rose-500/80" />
            <span className="h-3 w-3 rounded-full bg-amber-400/80" />
            <span className="h-3 w-3 rounded-full bg-emerald-500/80" />
            <Terminal className="ml-2 h-3.5 w-3.5 text-indigo-400" />
          </div>

          <div className="flex flex-wrap items-center gap-1.5">
            {TERMINAL_MODES.map((m, idx) => (
              <button
                key={m.id}
                type="button"
                onClick={() => setModeIdx(idx)}
                className={`rounded-lg px-2.5 py-1 font-mono text-xs transition-all ${
                  idx === modeIdx
                    ? 'bg-indigo-500/25 font-semibold text-indigo-200 ring-1 ring-indigo-400/40'
                    : 'text-slate-400 hover:bg-white/5 hover:text-slate-200'
                }`}
              >
                {m.label}
              </button>
            ))}
          </div>

          <button
            type="button"
            onClick={handleCopy}
            className="inline-flex items-center gap-1.5 rounded-lg border border-white/10 bg-white/5 px-2.5 py-1 font-mono text-xs text-slate-300 transition-colors hover:bg-white/10 hover:text-white"
          >
            {copied ? (
              <>
                <Check className="h-3.5 w-3.5 text-emerald-400" />
                <span className="text-emerald-300">Copied</span>
              </>
            ) : (
              <>
                <Copy className="h-3.5 w-3.5" />
                <span>Copy</span>
              </>
            )}
          </button>
        </div>

        {/* Mode Subtitle */}
        <div className="border-b border-white/5 bg-indigo-950/20 px-5 py-2 text-xs text-slate-400">
          {current.subtitle}
        </div>

        {/* Commands & Simulated Output */}
        <div className="p-6 font-mono text-xs leading-relaxed sm:text-sm">
          {current.commands.split('\n').map((line, i) => {
            const isComment = line.trim().startsWith('#');
            return (
              <div key={i} className="flex items-start gap-2.5 py-0.5">
                <span className="select-none font-bold text-indigo-400">
                  {isComment ? '#' : '➜'}
                </span>
                <span
                  className={
                    isComment ? 'text-slate-400 italic' : 'text-slate-100'
                  }
                >
                  {isComment ? line.replace(/^#\s?/, '') : line}
                </span>
              </div>
            );
          })}

          <div className="mt-4 space-y-1.5 border-t border-white/10 pt-4 text-xs">
            {current.output.map((outLine, i) => (
              <div key={i} className="flex items-start gap-2 text-emerald-400/90">
                <span className="select-none">✔</span>
                <span>{outLine}</span>
              </div>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}

/* ──────────────────────────────────────────────────────────────────────────
 * 8. Standards Infinite Marquee
 * ────────────────────────────────────────────────────────────────────────── */
const STANDARDS_BADGES = [
  'Dataspace Protocol 2025-1',
  'Eclipse DSP TCK 1.0.0-RC6',
  'W3C DCAT 3 & DCAT-AP 3.0.1',
  'SEMIC SHACL Validation',
  'W3C ODRL 2.2 Policies',
  'GNAP + OID4VCI & OID4VP',
  'did:jwk & did:web',
  'Gaia-X Trust Framework',
  'HashiCorp Vault mTLS',
  'Keycloak OIDC Multi-Tenancy',
  'OpenTelemetry OTLP',
  'Supervised Apache Kafka Relay',
];

export function StandardsMarquee() {
  const doubled = [...STANDARDS_BADGES, ...STANDARDS_BADGES];
  return (
    <div className="relative w-full max-w-6xl overflow-hidden py-4">
      <div
        aria-hidden="true"
        className="pointer-events-none absolute inset-y-0 left-0 z-10 w-20 bg-gradient-to-r from-background to-transparent"
      />
      <div
        aria-hidden="true"
        className="pointer-events-none absolute inset-y-0 right-0 z-10 w-20 bg-gradient-to-l from-background to-transparent"
      />
      <div className="animate-marquee gap-3">
        {doubled.map((item, idx) => (
          <span
            key={`${item}-${idx}`}
            className="mx-1.5 inline-flex items-center gap-2 rounded-full border border-border/70 bg-card/70 px-4 py-1.5 font-mono text-xs font-medium text-muted-foreground backdrop-blur-sm"
          >
            <Sparkles className="h-3 w-3 text-indigo-400" />
            {item}
          </span>
        ))}
      </div>
    </div>
  );
}

export { ExternalLink };
