# Extensions

Pluggable compile-time extension packages for Eunomia DS-Agent, kept separate from the core runtime
crates under [`../crates/`](../crates).

Inspired by modular dataspace connector layouts, `crates/` owns the core protocol agents and stable
contract SDKs (`policy-spi`, `controlplane-spi`, `dataplane-spi`), while `extensions/` holds optional domain
packages selected at build time via Cargo `ext_*` features, collected automatically through `linkme`
distributed slices, frozen once at boot, and exposed at `GET /api/v1/admin/extensions`.

> **Compile-time vs. out-of-process extensions:** Packages in this directory compile directly into
> the agent binary (`Modality::Native`, zero IPC overhead). Out-of-process extensions—remote gRPC
> policy attribute PIPs (`extensions.grpc`) and external HTTP DPS / gRPC data planes
> (`extensions.dataplanes`)—require no recompilation and are declared in the runtime YAML config.

---

## Directory Layout

Extensions are grouped by the domain plane they extend:

```text
extensions/
├── README.md               This guide: architecture, authoring, and recompilation
├── policy/                 ODRL vocabularies, operators, left operands, actions, constraint forms
│   ├── odrl-ethics/        W3C ODRL Ethical Profile (`eth:`) declarative commitments
│   └── odrl-ovc/           Gaia-X ODRL Verifiable Credentials profile (`ovc:constraint`, `ovc:refinement`)
├── control-plane/          Rules on the DSP messages of the peers (`Shape`, `Integrity`, `Domain`, `Profile`)
└── dataplane/              In-process data planes (`transfer.dataplane`)
```

---

## Extension Points & Contract Crates

An extension package never depends on `monolith` or on full agent crates (`policy-core` and
`policy-engine` are only used in `[dev-dependencies]` for hermetic tests; `agent_map.rs` checks it). Depend solely on the contract crate for your
extension point:

| Folder | Extension Point | Macro / Registration | Trait / Contract | SDK Crate |
|---|---|---|---|---|
| `policy/` | `policy.vocabulary` | `policy_spi::vocabulary!(...)` | Embedded `profile.yaml` | `policy-spi` |
| `policy/` | `policy.left_operand` | `#[policy_spi::left_operand(...)]` | `LeftOperandTrait` | `policy-spi` |
| `policy/` | `policy.operator` | `#[policy_spi::operator(...)]` | `OperatorTrait` | `policy-spi` |
| `policy/` | `policy.action` | `#[policy_spi::action(...)]` | `ActionTrait` | `policy-spi` |
| `policy/` | `policy.constraint_form` | `#[policy_spi::constraint_form(...)]` | `ConstraintFormTrait` | `policy-spi` |
| `control-plane/` | `<agent>.dsp.<message>` | `#[controlplane_spi::rules]` + `#[rule(...)]` | `Validator<DspMessage>` | `controlplane-spi` |
| `dataplane/` | `transfer.dataplane` | `#[dataplane_spi::dataplane(...)]` | `DataPlaneFacadeTrait` | `dataplane-spi` |

A new source protocol (beyond HTTP and Kafka) is not an extension point: the protocols of a
connector are part of its contract (`ProtocolSpec` in `connector-api`), so one is added there and in
`dataplane` (`engine/bindings`). A package that moves data its own way brings a whole data plane.

---

## Creating a New Extension

### 1. Scaffold the crate

Create a new folder under the matching domain directory—for example,
`extensions/policy/odrl-spatial/`:

```text
extensions/policy/odrl-spatial/
├── Cargo.toml
├── README.md
├── profile.yaml            # Optional: ODRL vocabulary metadata
├── src/
│   └── lib.rs
└── tests/
    └── services/
        └── main.rs
```

`Cargo.toml`:

```toml
[package]
name = "odrl-spatial"
version = "0.1.0"
edition = "2021"
description = "Spatial geofencing left operands and operators for ODRL policies"

[lib]
name = "odrl_spatial"
path = "src/lib.rs"

[dependencies]
policy-spi = { version = "0.4.0", path = "../../../crates/spi/policy" }
ymir-core = { workspace = true }

[dev-dependencies]
common-extensions = { workspace = true }
policy-core = { workspace = true }
policy-engine = { version = "0.4.0", path = "../../../crates/policy-engine" }
chrono = { workspace = true }
serde_json = { workspace = true }
tokio = { workspace = true }

[[test]]
name = "services"
path = "tests/services/main.rs"
```

### 2. Implement and tag the pieces

#### A. Declarative or technical ODRL vocabulary (`profile.yaml`)

If your extension introduces new ODRL terms (prefixes, actions, left operands, or operators),
declare them in `profile.yaml` and register the vocabulary in `src/lib.rs`. Terms marked
`enforcement: declarative` with no evaluator piece become signed contractual commitments (like
[`policy/odrl-ethics`](policy/odrl-ethics)); terms marked `enforcement: technical` must be backed by
a registered piece (or boot fails closed with an uncovered-term finding).

```rust
//! Spatial ODRL extension package.

pub mod operands;

policy_spi::vocabulary!(
    "spatial",
    include_str!("../profile.yaml"),
    "Spatial region conditions for ODRL offers and agreements."
);
```

#### B. Technical policy piece (`#[left_operand]`, `#[operator]`, `#[action]`, `#[constraint_form]`)

Annotate your trait implementation with the corresponding `policy_spi` attribute macro:

```rust
use policy_spi::entities::EvalContext;
use policy_spi::extensions::LeftOperandTrait;
use policy_spi::left_operand;
use ymir_core::errors::Outcome;

/// Evaluates the peer's jurisdiction claim or region attribute.
#[derive(Default)]
pub struct PeerRegionOperand;

#[left_operand("spatial:peerRegion", needs = [Peer])]
impl LeftOperandTrait for PeerRegionOperand {
    type Value = String;

    async fn value(&self, cx: &EvalContext) -> Outcome<String> {
        let peer = cx.peer()?;
        Ok(peer.id.clone())
    }
}
```

- **Stateful pieces (`fn build`):** If a piece needs configuration or database/infrastructure access
  at startup instead of `Default::default()`, add an associated constructor to its `impl` block:
  ```rust
  fn build(cx: &common_extensions::ExtensionContext) -> Outcome<Self> {
      let cfg: MySectionConfig = cx.section("my_extension")?;
      Ok(Self::new(cfg))
  }
  ```
- **Replacing a core piece (`replaces`):** Pass `replaces` in the macro attribute
  (e.g. `#[left_operand("odrl:count", needs = [Usage], replaces)]`) to override a built-in core
  piece with the same key. Non-core duplicate keys without `replaces` abort boot with
  `FindingCode::DuplicateKey`.

#### C. Control-plane DSP rule (`extensions/control-plane/`)

Depend on [`controlplane-spi`](../crates/spi/controlplane) and tag a function with
`#[rule("<checkpoint>", stage = Profile)]` to check the messages the peers send; `negotiation.dsp.*`
covers every message of an agent:

```rust
use controlplane_spi::{rules, DspMessage, Validator};

pub struct ExtraCatalogRules;

#[rules]
impl ExtraCatalogRules {
    /// Enforces dataspace-specific profile checks on incoming catalog requests.
    #[rule("catalog.dsp.catalog_request", stage = Profile)]
    fn check_profile() -> Validator<DspMessage> {
        Validator::new().ensure("filter", "required in this dataspace", |m: &DspMessage| {
            m.json.get("filter").is_some()
        })
    }
}
```

#### D. In-process data plane (`extensions/dataplane/`)

Depend on `dataplane-spi` and annotate `impl DataPlaneFacadeTrait` with `#[dataplane(...)]`:

```rust
use common_extensions::ExtensionContext;
use dataplane_spi::dataplane;
use dataplane_spi::hooks::DataPlaneFacadeTrait;
use ymir_core::errors::Outcome;

pub struct CustomS3DataPlane;

#[dataplane("custom-s3", profiles = [HTTP_PULL], labels = ["s3"], enforces_data_access)]
impl DataPlaneFacadeTrait for CustomS3DataPlane {
    fn build(_cx: &ExtensionContext) -> Outcome<Self> {
        Ok(Self)
    }
    // Implement the ten _pre / _post transfer lifecycle hooks...
}
```

### 3. Register the crate in the workspace and target binaries

1. **Workspace `Cargo.toml`:** Add the crate path under `[workspace].members`:
   ```toml
   # Extensions
   "extensions/policy/odrl-ovc",
   "extensions/policy/odrl-ethics",
   "extensions/policy/odrl-spatial",
   ```
2. **Binary `Cargo.toml` (`crates/monolith/Cargo.toml` and any standalone agent that uses it):**
   Declare an `ext_<name>` feature and an optional dependency with the **exact same `ext_<name>`
   alias**:
   ```toml
   [features]
   default = ["ext_odrl_ovc", "ext_odrl_ethics"]
   ext_odrl_ovc = ["dep:ext_odrl_ovc"]
   ext_odrl_ethics = ["dep:ext_odrl_ethics"]
   ext_odrl_spatial = ["dep:ext_odrl_spatial"]

   [dependencies]
   ext_odrl_spatial = { package = "odrl-spatial", version = "0.1.0", path = "../../extensions/policy/odrl-spatial", optional = true }
   ```
   Add `"ext_odrl_spatial"` to `default` only if it should ship enabled out of the box; leave it out
   of `default` if operators should opt in when compiling custom deployments.

   > **How linking works (`build.rs`):** Every binary crate's `build.rs` scans all enabled
   > `CARGO_FEATURE_EXT_*` variables and generates `use ext_<name> as _;` into `$OUT_DIR/extensions.rs`
   > (included by `src/main.rs`). You **never** need to edit `build.rs` or `src/main.rs`: naming the
   > feature and optional dependency `ext_<name>` is enough to keep the crate's `linkme` slices in
   > the final binary.

   | Extension Domain | Binaries to wire |
   |---|---|
   | `extensions/policy/*` | `monolith`, `catalog-agent`, `negotiation-agent`, `transfer-agent` |
   | `extensions/control-plane/*` | `monolith`, plus the owning DSP agent (`catalog-agent`, `negotiation-agent`, or `transfer-agent`) |
   | `extensions/dataplane/*` | `monolith`, `transfer-agent` |

3. **License headers:** Run `task banner` to add the canonical GPL-3.0 header to new `.rs` files.

### 4. Test the extension

In `tests/services/main.rs`, add `extern crate odrl_spatial;` so the test binary links your
`linkme` slices, freeze `FrozenExtensions` with `ExtensionContext::bare()`, and verify compilation
and PDP decisions without external infrastructure:

```bash
cargo test -p odrl-spatial
# or run every package under extensions/:
task extensions:test
```

---

## Selecting Extensions & Recompiling

Inspect all extension packages present in the repository and the `ext_*` features configured in
`monolith`:

```bash
task extensions:list
```

### Local binary recompilation (`Taskfile` & `cargo`)

Using `task build:monolith` (outputs `target/release/monolith`, or `target/debug/monolith` with
`PROFILE=dev`):

```bash
# 1. Default extensions (those listed in monolith's `default` feature)
task build:monolith

# 2. Core only — strip all optional extension packages
task build:monolith EXTENSIONS=none

# 3. Custom subset — link ONLY the listed ext_* features
task build:monolith EXTENSIONS=ext_odrl_ovc

# 4. Default extensions PLUS an opt-in extension not in `default`
task build:monolith EXTENSIONS=default,ext_odrl_spatial

# 5. Fast debug build while iterating
task build:monolith PROFILE=dev EXTENSIONS=ext_odrl_ovc,ext_odrl_spatial
```

Equivalent direct `cargo` commands (also applicable to standalone agents `-p catalog_agent`,
`-p negotiation_agent`, `-p transfer_agent`):

```bash
# Default extensions
cargo build --release -p monolith

# Core only
cargo build --release -p monolith --no-default-features

# Custom subset
cargo build --release -p monolith --no-default-features --features ext_odrl_ovc

# Default + extra opt-in extension
cargo build --release -p monolith --features ext_odrl_spatial
```

### Container image recompilation (`deployment/Dockerfile`)

`deployment/Dockerfile` copies both `crates/` and `extensions/` and accepts the `EXTENSIONS` build
argument (`default`, `none`, or a comma-separated feature list):

```bash
# 1. Certified image with default extensions
task docker:build:core

# 2. Image with a specific subset of extensions
task docker:build:core EXTENSIONS=ext_odrl_ovc IMAGE=ds-agent-ovc VERSION=0.4.0

# 3. Minimal core-only image (no optional extensions)
task docker:build:core EXTENSIONS=none IMAGE=ds-agent-core VERSION=0.4.0

# 4. Default extensions + custom opt-in extension via docker build directly
docker build \
  --build-arg EXTENSIONS=default,ext_odrl_spatial \
  -f deployment/Dockerfile \
  -t ds-agent:spatial .
```

### Verifying active extensions at runtime

Once the recompiled binary or container starts, query the administrative catalogue (or open the
**Extensions** view in the Admin Console) to confirm which packages, extension points, and
vocabularies are frozen in the running process:

```bash
curl -s http://localhost:1200/api/v1/admin/extensions | jq '.packages'
```
