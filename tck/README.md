# Eclipse Dataspace Protocol TCK (`1.0.0-RC6`)

This directory holds the configuration, resource mapping, and reference run log for the official
[Eclipse Dataspace Protocol Technology Compatibility Kit (`eclipse-dataspacetck/dsp-tck` `1.0.0-RC6`)](https://github.com/eclipse-dataspacetck/dsp-tck)
targeting **Dataspace Protocol `2025-1`**.

## How TCK Mode Works

Setting `DSP_TCK_MAPPING=/path/to/tck_mapping.json` activates the built-in TCK harness
(`crates/common/src/tck/`) in both Provider and Consumer monolith instances:

1. **Peer Authentication (`TckPeer`)** — The TCK runtime identifies itself as `TCK_PARTICIPANT` and
   presents `Authorization: Bearer TCK_PARTICIPANT` without holding an SSI/GNAP grant. Only when
   `DSP_TCK_MAPPING` is set do the DSP routers accept `TCK_PARTICIPANT` and emit it on callbacks to
   the TCK listener. In production (`DSP_TCK_MAPPING` unset), `TckPeer` and `/tck/*` initiation
   endpoints are never mounted.
2. **Dynamic Resource Lookup (`TckMapping`)** — `scripts/tck/populate_tck.sh` seeds isolated
   datasets, ODRL offers, connector instances, and Provider/Consumer agreements into both agents and
   writes `tck/tck_mapping.json`. `TckMapping` reads the JSON mapping dynamically so agents can boot
   before seeding runs.
3. **Autonomous Scenario Playback (`TckQueue` + `TckWorker`)** — `NegotiationTckScript`
   (`crates/negotiation-agent/src/protocols/dsp/services/tck/service.rs`) and `TransferTckScript`
   (`crates/transfer-agent/src/protocols/dsp/services/tck/service.rs`) drive the asynchronous
   counter-transitions expected by each TCK scenario (`OFFERED`, `AGREED`, `VERIFIED`, `FINALIZED`,
   `STARTED`, `SUSPENDED`, `COMPLETED`, `TERMINATED`).

## Running the Conformance Suite

### 1. Self-Contained Docker Mode (CI & Clean Checkout)

Requires only Docker (no sibling `heimdall` repository needed — uses the self-contained Gaia-X
`LegalPerson` + Fafnir + Mock Backend topology from `examples/docker-compose.yaml`):

```bash
bash scripts/tck/run-tck.sh --agents=standalone --tck=docker --teardown
```

### 2. Local Development Mode

Start Provider and Consumer locally with `DSP_TCK_MAPPING` enabled, then launch the TCK runner:

```bash
task deployment:dev:provider:tck
task deployment:dev:consumer:tck
bash scripts/tck/run-tck.sh --agents=local --tck=docker
```

### 3. Mini Docker + Heimdall Authority Mode

When a sibling `../heimdall` checkout is present:

```bash
bash scripts/tck/run-tck.sh --agents=docker --tck=docker
```

## Suite Coverage & Note on `TP:02-04` / `TP_C:02-04`

The `1.0.0-RC6` runtime executes **65 conformance test cases** across all six DSP `2025-1` suites
(**65 passed, 0 failed**):

| Suite | Role | Cases | Scope |
|---|---|---:|---|
| `MET` | Metadata | 1 | `/.well-known/dspace-version` protocol metadata (`MET:01-01`) |
| `CAT` | Catalog Provider | 3 | Catalog request, dataset request, missing dataset 404 (`CAT:01-01`..`01-03`) |
| `CN` | Negotiation Provider | 15 | Happy paths, counter-offers, terminations, illegal state rejections (`CN:01-01`..`03-04`) |
| `CN_C` | Negotiation Consumer | 16 | Consumer-initiated negotiations, offers, verification, illegal transitions (`CN_C:01-01`..`03-06`) |
| `TP` | Transfer Provider | 15 | HTTP Pull start, suspend/resume, completion, termination & negative checks (`TP:01-01`..`03-06`) |
| `TP_C` | Transfer Consumer | 15 | Consumer-initiated transfers, provider/consumer suspend & illegal transitions (`TP_C:01-01`..`03-06`) |

> **Why `TP:02-04` and `TP_C:02-04` do not appear in the runtime log:** In upstream
> `eclipse-dataspacetck/dsp-tck` `1.0.0-RC6`, the `TP:02-*` and `TP_C:02-*` test groups skip index
> `02-04` in their upstream JUnit numbering (jumping directly from `02-03` to `02-05`).
> `populate_tck.sh` still seeds `TP_02_04_AGREEMENTID` / `TP_C_02_04_AGREEMENTID` and
> `TransferTckScript` keeps the `TP0204` branch so Eunomia stays forward-compatible if a subsequent
> TCK release introduces a `02-04` scenario.
