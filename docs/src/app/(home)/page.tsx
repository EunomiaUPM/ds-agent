import Link from 'next/link';
import {
  Activity,
  ArrowRight,
  BookOpen,
  Boxes,
  Compass,
  Cpu,
  Database,
  ExternalLink,
  FileCode2,
  FileSignature,
  Flame,
  KeyRound,
  Layers,
  Lock,
  Network,
  Radio,
  Rocket,
  ShieldCheck,
  Terminal,
  Workflow,
  Zap,
} from 'lucide-react';
import {
  AnimatedCounter,
  InteractiveProtocolFlow,
  InteractiveQuickstartTerminal,
  ScrollProgressBar,
  ScrollReveal,
  ScrollTiltConsoleShowcase,
  SpotlightCard,
  StandardsMarquee,
} from '@/components/home-animations';
import { withBasePath } from '@/lib/base-path';

export default function HomePage() {
  return (
    <div className="relative flex flex-col items-center justify-center overflow-x-clip bg-transparent text-foreground">
      <ScrollProgressBar />

      <main className="container relative z-10 mx-auto flex flex-col items-center px-4 pt-12 pb-24 md:pt-20 lg:pt-24">
        {/* ═══════════════════════════════════════════════════════════════════
         * 1. HERO SECTION
         * ═══════════════════════════════════════════════════════════════════ */}
        <ScrollReveal direction="up" className="flex max-w-5xl flex-col items-center text-center">
          {/* Ecosystem Origin Pill */}
          <a
            href="https://eunomia.dit.upm.es/"
            target="_blank"
            rel="noreferrer"
            className="group mb-6 inline-flex items-center gap-2.5 rounded-full border border-indigo-500/30 bg-indigo-500/10 px-4 py-1.5 text-xs font-medium text-indigo-600 backdrop-blur-md transition-all hover:border-indigo-400/60 hover:bg-indigo-500/15 dark:text-indigo-300"
          >
            <span className="relative flex h-2 w-2">
              <span className="animate-pulse-ring absolute inline-flex h-full w-full rounded-full bg-emerald-400" />
              <span className="relative inline-flex h-2 w-2 rounded-full bg-emerald-400" />
            </span>
            <span>Eunomia Dataspace Framework · GING @ DIT-UPM</span>
            <ExternalLink className="h-3 w-3 opacity-70 transition-transform group-hover:translate-x-0.5" />
          </a>

          {/* Brand Emblem */}
          <div className="animate-float-gentle mb-6 flex items-center justify-center">
            <img
              src={withBasePath('/brand/eunomia_logo_lg_light.svg')}
              alt="Eunomia Secure Data Spaces"
              className="hidden h-14 w-auto drop-shadow-[0_0_28px_rgba(99,102,241,0.4)] dark:block md:h-16"
            />
            <img
              src={withBasePath('/brand/eunomia_logo_lg_dark.svg')}
              alt="Eunomia Secure Data Spaces"
              className="block h-14 w-auto dark:hidden md:h-16"
            />
          </div>

          {/* Headline */}
          <h1 className="text-4xl font-extrabold leading-[1.08] tracking-tight sm:text-5xl md:text-6xl lg:text-7xl">
            Share data on{' '}
            <span className="animate-gradient-text bg-gradient-to-r from-indigo-400 via-cyan-400 to-violet-400 bg-clip-text text-transparent">
              your own terms.
            </span>
          </h1>

          <p className="mt-6 max-w-3xl text-base leading-relaxed text-muted-foreground sm:text-lg md:text-xl">
            <strong>Eunomia DS-Agent</strong> is a Rust-native{' '}
            <span className="text-foreground font-medium">Dataspace Protocol 2025-1</span>{' '}
            connector for sovereign data sharing. One single-binary agent plays both{' '}
            <span className="text-foreground font-medium">Provider</span> and{' '}
            <span className="text-foreground font-medium">Consumer</span>—combining verifiable
            credentials, DCAT-AP 3.0.1 catalogs, ODRL contract negotiation, and a zero-leak HTTP
            &amp; Kafka data plane.
          </p>

          {/* Primary CTAs */}
          <div className="mt-9 flex flex-wrap items-center justify-center gap-3.5">
            <Link
              href="/docs"
              className="group inline-flex h-11 items-center justify-center gap-2 rounded-xl bg-indigo-600 px-7 text-sm font-semibold text-white shadow-[0_10px_30px_-8px_rgba(79,70,229,0.75)] transition-all hover:-translate-y-0.5 hover:bg-indigo-500"
            >
              <span>Read the Docs</span>
              <ArrowRight className="h-4 w-4 transition-transform group-hover:translate-x-1" />
            </Link>

            <Link
              href="/docs/tutorials"
              className="inline-flex h-11 items-center justify-center gap-2 rounded-xl border border-indigo-500/35 bg-indigo-500/10 px-6 text-sm font-semibold text-indigo-600 backdrop-blur-sm transition-all hover:-translate-y-0.5 hover:bg-indigo-500/20 dark:text-indigo-300"
            >
              <Terminal className="h-4 w-4" />
              <span>Flow-by-Flow Tutorials</span>
            </Link>

            <a
              href="https://github.com/EunomiaUPM/ds-agent"
              target="_blank"
              rel="noreferrer"
              className="inline-flex h-11 items-center justify-center gap-2 rounded-xl border border-border bg-card/70 px-6 text-sm font-medium text-foreground backdrop-blur-sm transition-all hover:-translate-y-0.5 hover:border-foreground/30 hover:bg-accent"
            >
              <span>GitHub</span>
              <ExternalLink className="h-3.5 w-3.5 opacity-70" />
            </a>
          </div>
        </ScrollReveal>

        {/* Infinite Standards Ticker */}
        <ScrollReveal direction="up" delay={120} className="mt-12 w-full flex justify-center">
          <StandardsMarquee />
        </ScrollReveal>

        {/* ═══════════════════════════════════════════════════════════════════
         * 2. SCROLL-DRIVEN 3D ADMIN CONSOLE SHOWCASE
         * ═══════════════════════════════════════════════════════════════════ */}
        <section className="mt-14 flex w-full flex-col items-center">
          <ScrollReveal direction="scale" className="w-full flex justify-center">
            <ScrollTiltConsoleShowcase />
          </ScrollReveal>
        </section>

        {/* ═══════════════════════════════════════════════════════════════════
         * 3. ENGINEERING METRICS STRIP (COUNT-UP ON SCROLL)
         * ═══════════════════════════════════════════════════════════════════ */}
        <section className="mt-24 w-full max-w-6xl">
          <div className="grid grid-cols-2 gap-4 md:grid-cols-4">
            <ScrollReveal direction="up" delay={0}>
              <div className="rounded-2xl border border-border/70 bg-card/60 p-6 text-center backdrop-blur-md">
                <div className="text-3xl font-extrabold tracking-tight text-indigo-500 dark:text-indigo-400 sm:text-4xl">
                  <AnimatedCounter target={200} prefix="~" suffix=" MB" />
                </div>
                <div className="mt-1.5 text-xs font-semibold uppercase tracking-wider text-foreground">
                  Full Stack At Rest
                </div>
                <p className="mt-1 text-xs text-muted-foreground">
                  Agent + Wallet + Postgres + Redis ready for Edge &amp; Cloud
                </p>
              </div>
            </ScrollReveal>

            <ScrollReveal direction="up" delay={90}>
              <div className="rounded-2xl border border-border/70 bg-card/60 p-6 text-center backdrop-blur-md">
                <div className="text-3xl font-extrabold tracking-tight text-cyan-500 dark:text-cyan-400 sm:text-4xl">
                  <AnimatedCounter target={10} />
                </div>
                <div className="mt-1.5 text-xs font-semibold uppercase tracking-wider text-foreground">
                  Hexagonal Rust Crates
                </div>
                <p className="mt-1 text-xs text-muted-foreground">
                  Composed in one zero-overhead single-binary monolith
                </p>
              </div>
            </ScrollReveal>

            <ScrollReveal direction="up" delay={180}>
              <div className="rounded-2xl border border-border/70 bg-card/60 p-6 text-center backdrop-blur-md">
                <div className="text-3xl font-extrabold tracking-tight text-violet-500 dark:text-violet-400 sm:text-4xl">
                  <AnimatedCounter target={10} />
                </div>
                <div className="mt-1.5 text-xs font-semibold uppercase tracking-wider text-foreground">
                  Jupyter Notebooks
                </div>
                <p className="mt-1 text-xs text-muted-foreground">
                  Executable tutorials covering SSI, DCAT-AP, DSP &amp; Dataplane
                </p>
              </div>
            </ScrollReveal>

            <ScrollReveal direction="up" delay={270}>
              <div className="rounded-2xl border border-border/70 bg-card/60 p-6 text-center backdrop-blur-md">
                <div className="text-3xl font-extrabold tracking-tight text-emerald-500 dark:text-emerald-400 sm:text-4xl">
                  <AnimatedCounter target={100} suffix="%" />
                </div>
                <div className="mt-1.5 text-xs font-semibold uppercase tracking-wider text-foreground">
                  Open Standards
                </div>
                <p className="mt-1 text-xs text-muted-foreground">
                  Checked against Eclipse DSP TCK 1.0.0-RC6 with zero lock-in
                </p>
              </div>
            </ScrollReveal>
          </div>
        </section>

        {/* ═══════════════════════════════════════════════════════════════════
         * 4. INTERACTIVE DATASPACE PROTOCOL PACKET FLOW
         * ═══════════════════════════════════════════════════════════════════ */}
        <section className="mt-28 flex w-full flex-col items-center">
          <ScrollReveal direction="up" className="mb-10 max-w-3xl text-center">
            <span className="font-mono text-xs font-semibold uppercase tracking-widest text-indigo-500 dark:text-indigo-400">
              How An Exchange Works
            </span>
            <h2 className="mt-2 text-3xl font-bold tracking-tight sm:text-4xl">
              From decentralized trust to governed delivery
            </h2>
            <p className="mt-3 text-muted-foreground">
              Every participant runs its own DS-Agent and keeps its data at home. Follow the four
              protocol phases across Heimdall, Consumer, Provider, and private back-end systems.
            </p>
          </ScrollReveal>

          <ScrollReveal direction="up" delay={100} className="w-full flex justify-center">
            <InteractiveProtocolFlow />
          </ScrollReveal>
        </section>

        {/* ═══════════════════════════════════════════════════════════════════
         * 5. BENTO CAPABILITIES GRID (MOUSE-SPOTLIGHT + STAGGERED REVEAL)
         * ═══════════════════════════════════════════════════════════════════ */}
        <section className="mt-28 w-full max-w-6xl">
          <ScrollReveal direction="up" className="mb-12 text-center">
            <span className="font-mono text-xs font-semibold uppercase tracking-widest text-cyan-500 dark:text-cyan-400">
              Built For Production Dataspaces
            </span>
            <h2 className="mt-2 text-3xl font-bold tracking-tight sm:text-4xl">
              Every building block in a single sovereign binary
            </h2>
          </ScrollReveal>

          <div className="grid grid-cols-1 gap-5 md:grid-cols-6">
            {/* Large Card 1 (4 cols): Governed HTTP & Kafka Data Plane */}
            <ScrollReveal direction="up" delay={0} className="md:col-span-4">
              <SpotlightCard className="h-full p-7" accent="rgba(56, 189, 248, 0.2)">
                <div className="flex items-center gap-3">
                  <div className="flex h-11 w-11 items-center justify-center rounded-xl border border-cyan-500/30 bg-cyan-500/10 text-cyan-400">
                    <Zap className="h-5 w-5" />
                  </div>
                  <div>
                    <span className="font-mono text-[11px] uppercase tracking-wider text-cyan-400">
                      crates/connector · crates/dataplane
                    </span>
                    <h3 className="text-xl font-bold">
                      Zero-Leak HTTP Pull, Webhook Push &amp; Supervised Kafka Relay
                    </h3>
                  </div>
                </div>
                <p className="mt-4 text-sm leading-relaxed text-muted-foreground">
                  Bind DCAT distributions to declarative <code>ConnectorTemplate</code> blueprints
                  supporting <code>NO_AUTH</code>, <code>API_KEY</code>, <code>BEARER_TOKEN</code>,{' '}
                  <code>BASIC</code>, and <code>OAUTH2</code>. Upstream secrets resolve at runtime
                  from HashiCorp Vault and never leave the Provider. Kafka push transfers spawn
                  supervised workers under Redis distributed leases with ordered{' '}
                  <code>X-Kafka-*</code> header propagation and pause/resume offset continuity.
                </p>
                <div className="mt-5 flex flex-wrap gap-2 font-mono text-xs">
                  <span className="rounded-md border border-cyan-500/30 bg-cyan-500/10 px-2.5 py-1 text-cyan-600 dark:text-cyan-300">
                    {'{{__RUNTIME_SECRET_{/vault/key}__}}'}
                  </span>
                  <span className="rounded-md border border-indigo-500/30 bg-indigo-500/10 px-2.5 py-1 text-indigo-600 dark:text-indigo-300">
                    {'{{__RUNTIME_INGRESS__}}'}
                  </span>
                  <span className="rounded-md border border-emerald-500/30 bg-emerald-500/10 px-2.5 py-1 text-emerald-600 dark:text-emerald-300">
                    {'{{__RUNTIME_JSON_{.subscription.id}__}}'}
                  </span>
                </div>
              </SpotlightCard>
            </ScrollReveal>

            {/* Card 2 (2 cols): Self-Sovereign Identity */}
            <ScrollReveal direction="up" delay={80} className="md:col-span-2">
              <SpotlightCard className="h-full p-7" accent="rgba(16, 185, 129, 0.2)">
                <div className="flex h-11 w-11 items-center justify-center rounded-xl border border-emerald-500/30 bg-emerald-500/10 text-emerald-400">
                  <ShieldCheck className="h-5 w-5" />
                </div>
                <h3 className="mt-4 text-xl font-bold">Self-Sovereign Identity</h3>
                <p className="mt-2 text-sm leading-relaxed text-muted-foreground">
                  Dedicated <strong>Fafnir</strong> wallet &amp; DID (<code>did:jwk</code> or{' '}
                  <code>did:web</code>) per agent. Obtain VCs via <strong>OID4VCI</strong> from
                  Heimdall or self-attest <strong>Gaia-X</strong> LegalPerson credentials, and
                  authenticate peers over <strong>GNAP + OID4VP</strong>.
                </p>
              </SpotlightCard>
            </ScrollReveal>

            {/* Card 3 (2 cols): DCAT-AP 3.0.1 & JSON Schemas */}
            <ScrollReveal direction="up" delay={120} className="md:col-span-2">
              <SpotlightCard className="h-full p-7" accent="rgba(139, 92, 246, 0.2)">
                <div className="flex h-11 w-11 items-center justify-center rounded-xl border border-violet-500/30 bg-violet-500/10 text-violet-400">
                  <Database className="h-5 w-5" />
                </div>
                <h3 className="mt-4 text-xl font-bold">DCAT-AP 3.0.1 &amp; SHACL</h3>
                <p className="mt-2 text-sm leading-relaxed text-muted-foreground">
                  Import and export catalogs in JSON-LD, Turtle, N-Triples, or RDF/XML validated
                  against official SEMIC SHACL shapes. Infer and host immutable JSON Schemas directly
                  on the agent.
                </p>
              </SpotlightCard>
            </ScrollReveal>

            {/* Card 4 (2 cols): Composable ODRL Governance */}
            <ScrollReveal direction="up" delay={180} className="md:col-span-2">
              <SpotlightCard className="h-full p-7" accent="rgba(236, 72, 153, 0.2)">
                <div className="flex h-11 w-11 items-center justify-center rounded-xl border border-pink-500/30 bg-pink-500/10 text-pink-400">
                  <FileSignature className="h-5 w-5" />
                </div>
                <h3 className="mt-4 text-xl font-bold">ODRL Policy Composer</h3>
                <p className="mt-2 text-sm leading-relaxed text-muted-foreground">
                  Turn reusable ODRL policy, rule, and constraint templates into concrete dataset
                  offers in a single API call, enforced across negotiation, transfer, and dataplane
                  control points.
                </p>
              </SpotlightCard>
            </ScrollReveal>

            {/* Card 5 (2 cols): Vault Keystore & Keycloak OIDC */}
            <ScrollReveal direction="up" delay={240} className="md:col-span-2">
              <SpotlightCard className="h-full p-7" accent="rgba(245, 158, 11, 0.2)">
                <div className="flex h-11 w-11 items-center justify-center rounded-xl border border-amber-500/30 bg-amber-500/10 text-amber-400">
                  <Lock className="h-5 w-5" />
                </div>
                <h3 className="mt-4 text-xl font-bold">Vault mTLS &amp; Multi-Tenancy</h3>
                <p className="mt-2 text-sm leading-relaxed text-muted-foreground">
                  Optimistically versioned parameters and write-only secrets in HashiCorp Vault with
                  mTLS, paired with hierarchical role isolation (<code>/admin/org/...</code>) via
                  Keycloak OIDC.
                </p>
              </SpotlightCard>
            </ScrollReveal>

            {/* Card 6 (3 cols): Transactional Event Bus */}
            <ScrollReveal direction="up" delay={140} className="md:col-span-3">
              <SpotlightCard className="h-full p-7" accent="rgba(99, 102, 241, 0.22)">
                <div className="flex items-center gap-3">
                  <div className="flex h-11 w-11 items-center justify-center rounded-xl border border-indigo-500/30 bg-indigo-500/10 text-indigo-400">
                    <Radio className="h-5 w-5" />
                  </div>
                  <h3 className="text-xl font-bold">Outbox Event Bus, SSE &amp; DLQ</h3>
                </div>
                <p className="mt-3 text-sm leading-relaxed text-muted-foreground">
                  Every domain mutation publishes an attested v2.0 <code>EventEnvelope</code> with
                  SHA-256 payload digests and W3C <code>traceparent</code> correlation. Stream live
                  over SSE or deliver to HMAC-signed webhooks with retries and Dead Letter Queue
                  replay.
                </p>
              </SpotlightCard>
            </ScrollReveal>

            {/* Card 7 (3 cols): OpenTelemetry Observability */}
            <ScrollReveal direction="up" delay={220} className="md:col-span-3">
              <SpotlightCard className="h-full p-7" accent="rgba(52, 211, 153, 0.2)">
                <div className="flex items-center gap-3">
                  <div className="flex h-11 w-11 items-center justify-center rounded-xl border border-emerald-500/30 bg-emerald-500/10 text-emerald-400">
                    <Activity className="h-5 w-5" />
                  </div>
                  <h3 className="text-xl font-bold">Full-Stack OpenTelemetry</h3>
                </div>
                <p className="mt-3 text-sm leading-relaxed text-muted-foreground">
                  Turnkey observability compose stack pairing an OTLP Collector with{' '}
                  <strong>Jaeger</strong> distributed traces (<code>:16686</code>),{' '}
                  <strong>Prometheus</strong> metrics (<code>:9090</code>), <strong>Loki</strong>{' '}
                  logs (<code>:3100</code>), and pre-provisioned <strong>Grafana</strong> dashboards
                  (<code>:3000</code>).
                </p>
              </SpotlightCard>
            </ScrollReveal>
          </div>
        </section>

        {/* ═══════════════════════════════════════════════════════════════════
         * 6. INTERACTIVE MULTI-MODE QUICKSTART TERMINAL
         * ═══════════════════════════════════════════════════════════════════ */}
        <section className="mt-28 flex w-full flex-col items-center">
          <ScrollReveal direction="up" className="mb-10 max-w-2xl text-center">
            <span className="font-mono text-xs font-semibold uppercase tracking-widest text-emerald-500 dark:text-emerald-400">
              Up &amp; Running In Minutes
            </span>
            <h2 className="mt-2 text-3xl font-bold tracking-tight sm:text-4xl">
              Pick how you want to launch DS-Agent
            </h2>
            <p className="mt-3 text-muted-foreground">
              From a zero-dependency 15-minute Docker playground to hot-reloaded Rust source builds,
              OpenTelemetry tracing, and interactive JupyterLab notebooks.
            </p>
          </ScrollReveal>

          <ScrollReveal direction="up" delay={100} className="w-full flex justify-center">
            <InteractiveQuickstartTerminal />
          </ScrollReveal>
        </section>

        {/* ═══════════════════════════════════════════════════════════════════
         * 7. EUNOMIA ECOSYSTEM & HEIMDALL TRUST AUTHORITY
         * ═══════════════════════════════════════════════════════════════════ */}
        <section className="mt-28 w-full max-w-6xl">
          <ScrollReveal direction="up">
            <div className="relative overflow-hidden rounded-3xl border border-indigo-500/30 bg-gradient-to-br from-indigo-950/50 via-card/90 to-cyan-950/40 p-8 shadow-2xl backdrop-blur-md md:p-12">
              <div className="grid grid-cols-1 items-center gap-10 lg:grid-cols-12">
                <div className="lg:col-span-6">
                  <span className="inline-flex items-center gap-2 rounded-full border border-indigo-400/35 bg-indigo-500/15 px-3 py-1 font-mono text-xs font-semibold text-indigo-300">
                    <Network className="h-3.5 w-3.5" />
                    THE EUNOMIA DATASPACE ECOSYSTEM
                  </span>
                  <h2 className="mt-4 text-3xl font-bold tracking-tight sm:text-4xl">
                    Part of a cohesive open-source sovereign data stack
                  </h2>
                  <p className="mt-4 text-sm leading-relaxed text-muted-foreground sm:text-base">
                    DS-Agent is the participant connector of the{' '}
                    <a
                      href="https://eunomia.dit.upm.es/"
                      target="_blank"
                      rel="noreferrer"
                      className="font-semibold text-indigo-500 underline decoration-indigo-500/40 underline-offset-4 hover:text-indigo-400 dark:text-indigo-300"
                    >
                      Eunomia Framework
                    </a>
                    , engineered at the{' '}
                    <strong>Universidad Politécnica de Madrid (DIT-UPM)</strong>. Pair DS-Agent with{' '}
                    <strong>Heimdall</strong>—the dataspace Trust Authority and Verifiable
                    Credential issuer—to run a complete multi-organization dataspace aligned with
                    Gaia-X, IDSA, and DSSC.
                  </p>

                  <div className="mt-7 flex flex-wrap gap-3">
                    <a
                      href="https://eunomia.dit.upm.es/"
                      target="_blank"
                      rel="noreferrer"
                      className="inline-flex items-center gap-2 rounded-xl bg-indigo-600 px-5 py-2.5 text-sm font-semibold text-white shadow transition-all hover:-translate-y-0.5 hover:bg-indigo-500"
                    >
                      <Compass className="h-4 w-4" />
                      <span>Explore eunomia.dit.upm.es</span>
                      <ExternalLink className="h-3.5 w-3.5" />
                    </a>
                    <a
                      href="https://github.com/EunomiaUPM/heimdall"
                      target="_blank"
                      rel="noreferrer"
                      className="inline-flex items-center gap-2 rounded-xl border border-amber-400/40 bg-amber-500/10 px-5 py-2.5 text-sm font-semibold text-amber-600 transition-all hover:-translate-y-0.5 hover:bg-amber-500/20 dark:text-amber-300"
                    >
                      <ShieldCheck className="h-4 w-4" />
                      <span>Heimdall Authority Repo</span>
                      <ExternalLink className="h-3.5 w-3.5" />
                    </a>
                    <Link
                      href="/docs/ecosystem"
                      className="inline-flex items-center gap-2 rounded-xl border border-border bg-background/60 px-5 py-2.5 text-sm font-medium text-foreground transition-all hover:bg-accent"
                    >
                      <span>Ecosystem Guide</span>
                      <ArrowRight className="h-4 w-4" />
                    </Link>
                  </div>
                </div>

                <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2 lg:col-span-6">
                  <a
                    href="https://github.com/EunomiaUPM/heimdall"
                    target="_blank"
                    rel="noreferrer"
                    className="group rounded-2xl border border-amber-400/30 bg-background/65 p-5 transition-all hover:-translate-y-1 hover:border-amber-400/60"
                  >
                    <div className="flex items-center justify-between">
                      <span className="rounded-md bg-amber-500/15 px-2 py-0.5 font-mono text-[10px] font-semibold text-amber-500 dark:text-amber-300">
                        TRUST ANCHOR
                      </span>
                      <ExternalLink className="h-3.5 w-3.5 text-muted-foreground group-hover:text-amber-400" />
                    </div>
                    <h3 className="mt-3 text-lg font-bold">Heimdall</h3>
                    <p className="mt-1 text-xs leading-relaxed text-muted-foreground">
                      Dataspace Authority &amp; OID4VCI Verifiable Credential issuer feeding
                      cryptographic trust and Gaia-X alignment into the network.
                    </p>
                  </a>

                  <Link
                    href="/docs"
                    className="group rounded-2xl border border-indigo-400/40 bg-background/65 p-5 transition-all hover:-translate-y-1 hover:border-indigo-400/70"
                  >
                    <div className="flex items-center justify-between">
                      <span className="rounded-md bg-indigo-500/15 px-2 py-0.5 font-mono text-[10px] font-semibold text-indigo-500 dark:text-indigo-300">
                        CONNECTOR
                      </span>
                      <ArrowRight className="h-3.5 w-3.5 text-muted-foreground group-hover:text-indigo-400" />
                    </div>
                    <h3 className="mt-3 text-lg font-bold">DS-Agent</h3>
                    <p className="mt-1 text-xs leading-relaxed text-muted-foreground">
                      Participant connector implementing DSP 2025-1, DCAT 3 catalogs, ODRL
                      agreements, embedded Admin Console, and HTTP/Kafka dataplane.
                    </p>
                  </Link>

                  <a
                    href="https://github.com/EunomiaUPM/ymir"
                    target="_blank"
                    rel="noreferrer"
                    className="group rounded-2xl border border-cyan-400/30 bg-background/65 p-5 transition-all hover:-translate-y-1 hover:border-cyan-400/60"
                  >
                    <div className="flex items-center justify-between">
                      <span className="rounded-md bg-cyan-500/15 px-2 py-0.5 font-mono text-[10px] font-semibold text-cyan-600 dark:text-cyan-300">
                        SHARED CORE
                      </span>
                      <ExternalLink className="h-3.5 w-3.5 text-muted-foreground group-hover:text-cyan-400" />
                    </div>
                    <h3 className="mt-3 text-lg font-bold">Ymir &amp; @eunomia/ui</h3>
                    <p className="mt-1 text-xs leading-relaxed text-muted-foreground">
                      Shared Rust workspace (boot, vault, crypto, oid4vc, gnap, gaiax, events,
                      oauth) and React design system powering every Eunomia node.
                    </p>
                  </a>

                  <a
                    href="https://eunomia.dit.upm.es/"
                    target="_blank"
                    rel="noreferrer"
                    className="group rounded-2xl border border-violet-400/30 bg-background/65 p-5 transition-all hover:-translate-y-1 hover:border-violet-400/60"
                  >
                    <div className="flex items-center justify-between">
                      <span className="rounded-md bg-violet-500/15 px-2 py-0.5 font-mono text-[10px] font-semibold text-violet-600 dark:text-violet-300">
                        WALLET &amp; FEDERATION
                      </span>
                      <ExternalLink className="h-3.5 w-3.5 text-muted-foreground group-hover:text-violet-400" />
                    </div>
                    <h3 className="mt-3 text-lg font-bold">Fafnir &amp; Federation</h3>
                    <p className="mt-1 text-xs leading-relaxed text-muted-foreground">
                      Local Vault-backed SSI wallet per participant, plus Federated Catalog
                      discovery and multi-node dataspace orchestration.
                    </p>
                  </a>
                </div>
              </div>
            </div>
          </ScrollReveal>
        </section>

        {/* ═══════════════════════════════════════════════════════════════════
         * 8. PROGRESSIVE DOCUMENTATION LEVELS (4 ENTRY POINTS)
         * ═══════════════════════════════════════════════════════════════════ */}
        <section className="mt-28 w-full max-w-6xl">
          <ScrollReveal direction="up" className="mb-12 text-center">
            <span className="font-mono text-xs font-semibold uppercase tracking-widest text-indigo-500 dark:text-indigo-400">
              Structured Learning Path
            </span>
            <h2 className="mt-2 text-3xl font-bold tracking-tight sm:text-4xl">
              Explore documentation by depth level
            </h2>
            <p className="mt-3 text-muted-foreground">
              Whether you are evaluating dataspace concepts, configuring production YAML &amp;
              observability, or running step-by-step cURL &amp; Jupyter workflows.
            </p>
          </ScrollReveal>

          <div className="grid grid-cols-1 gap-5 sm:grid-cols-2 lg:grid-cols-4">
            <ScrollReveal direction="up" delay={0}>
              <Link href="/docs" className="block h-full">
                <SpotlightCard className="flex h-full flex-col justify-between p-6">
                  <div>
                    <span className="inline-flex items-center gap-1.5 rounded-full bg-indigo-500/15 px-2.5 py-0.5 font-mono text-[11px] font-semibold text-indigo-500 dark:text-indigo-300">
                      LEVEL 1 · OVERVIEW
                    </span>
                    <div className="mt-4 flex h-10 w-10 items-center justify-center rounded-lg border bg-muted/50 text-indigo-400">
                      <BookOpen className="h-5 w-5" />
                    </div>
                    <h3 className="mt-3 text-lg font-bold">Concepts &amp; Requirements</h3>
                    <p className="mt-2 text-xs leading-relaxed text-muted-foreground">
                      Understand what DS-Agent solves, its 10-crate hexagonal architecture, hardware
                      and software requirements per profile, and the Eunomia + Heimdall ecosystem.
                    </p>
                  </div>
                  <span className="mt-5 inline-flex items-center gap-1 text-xs font-semibold text-indigo-500 dark:text-indigo-400">
                    Start here <ArrowRight className="h-3.5 w-3.5" />
                  </span>
                </SpotlightCard>
              </Link>
            </ScrollReveal>

            <ScrollReveal direction="up" delay={80}>
              <Link href="/docs/deployment" className="block h-full">
                <SpotlightCard className="flex h-full flex-col justify-between p-6">
                  <div>
                    <span className="inline-flex items-center gap-1.5 rounded-full bg-cyan-500/15 px-2.5 py-0.5 font-mono text-[11px] font-semibold text-cyan-600 dark:text-cyan-300">
                      LEVEL 2 · OPERATIONS
                    </span>
                    <div className="mt-4 flex h-10 w-10 items-center justify-center rounded-lg border bg-muted/50 text-cyan-400">
                      <Rocket className="h-5 w-5" />
                    </div>
                    <h3 className="mt-3 text-lg font-bold">Deploy, YAML &amp; Observability</h3>
                    <p className="mt-2 text-xs leading-relaxed text-muted-foreground">
                      Boot Mini, Dev, or Prod Vault-mTLS topologies, master every section of the
                      YAML config file, and wire up Jaeger, Prometheus, Loki &amp; Grafana.
                    </p>
                  </div>
                  <span className="mt-5 inline-flex items-center gap-1 text-xs font-semibold text-cyan-600 dark:text-cyan-400">
                    Deploy stack <ArrowRight className="h-3.5 w-3.5" />
                  </span>
                </SpotlightCard>
              </Link>
            </ScrollReveal>

            <ScrollReveal direction="up" delay={160}>
              <Link href="/docs/tutorials" className="block h-full">
                <SpotlightCard className="flex h-full flex-col justify-between p-6">
                  <div>
                    <span className="inline-flex items-center gap-1.5 rounded-full bg-violet-500/15 px-2.5 py-0.5 font-mono text-[11px] font-semibold text-violet-600 dark:text-violet-300">
                      LEVEL 3 · HANDS-ON
                    </span>
                    <div className="mt-4 flex h-10 w-10 items-center justify-center rounded-lg border bg-muted/50 text-violet-400">
                      <Workflow className="h-5 w-5" />
                    </div>
                    <h3 className="mt-3 text-lg font-bold">All Flows (cURL + Console UI)</h3>
                    <p className="mt-2 text-xs leading-relaxed text-muted-foreground">
                      Walk through every flow one by one—Onboarding, Keystore, Schemas, Publishing,
                      Negotiation, HTTP/Kafka Transfers &amp; Webhooks—with cURL and real UI
                      screenshots.
                    </p>
                  </div>
                  <span className="mt-5 inline-flex items-center gap-1 text-xs font-semibold text-violet-600 dark:text-violet-400">
                    Follow tutorials <ArrowRight className="h-3.5 w-3.5" />
                  </span>
                </SpotlightCard>
              </Link>
            </ScrollReveal>

            <ScrollReveal direction="up" delay={240}>
              <Link href="/docs/jupyter-tutorials" className="block h-full">
                <SpotlightCard className="flex h-full flex-col justify-between p-6">
                  <div>
                    <span className="inline-flex items-center gap-1.5 rounded-full bg-emerald-500/15 px-2.5 py-0.5 font-mono text-[11px] font-semibold text-emerald-600 dark:text-emerald-300">
                      LEVEL 4 · INTERACTIVE
                    </span>
                    <div className="mt-4 flex h-10 w-10 items-center justify-center rounded-lg border bg-muted/50 text-emerald-400">
                      <FileCode2 className="h-5 w-5" />
                    </div>
                    <h3 className="mt-3 text-lg font-bold">JupyterLab Notebooks</h3>
                    <p className="mt-2 text-xs leading-relaxed text-muted-foreground">
                      Walk the nine-step Python notebook tutorial in <code>static/tutorial/</code> to
                      test DSP state machines, SHACL validation, and dataplane proxies live.
                    </p>
                  </div>
                  <span className="mt-5 inline-flex items-center gap-1 text-xs font-semibold text-emerald-600 dark:text-emerald-400">
                    Launch Jupyter <ArrowRight className="h-3.5 w-3.5" />
                  </span>
                </SpotlightCard>
              </Link>
            </ScrollReveal>
          </div>
        </section>

        {/* Footer attribution */}
        <footer className="mt-24 w-full max-w-6xl border-t border-border/60 pt-8 text-center text-xs text-muted-foreground">
          <div className="flex flex-col items-center justify-between gap-4 sm:flex-row">
            <div className="flex items-center gap-2">
              <Cpu className="h-4 w-4 text-indigo-400" />
              <span>
                Developed by <strong>GING</strong> (Next Generation Internet Group) · DIT ·{' '}
                <strong>Universidad Politécnica de Madrid</strong>
              </span>
            </div>
            <div className="flex flex-wrap items-center gap-4">
              <a
                href="https://eunomia.dit.upm.es/"
                target="_blank"
                rel="noreferrer"
                className="hover:text-foreground"
              >
                eunomia.dit.upm.es
              </a>
              <a
                href="https://github.com/EunomiaUPM/heimdall"
                target="_blank"
                rel="noreferrer"
                className="hover:text-foreground"
              >
                Heimdall
              </a>
              <a
                href="https://github.com/EunomiaUPM/ds-agent"
                target="_blank"
                rel="noreferrer"
                className="hover:text-foreground"
              >
                GitHub
              </a>
              <span>GPL-3.0-or-later</span>
            </div>
          </div>
        </footer>
      </main>
    </div>
  );
}
