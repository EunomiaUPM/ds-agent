# controlplane-spi

The plug of the control plane: a package adds checks to the DSP messages the peers send, in the
catalog, the negotiation or the transfer. It depends only on this crate.

A rule reads a `DspMessage`: who sent it, the JSON as written and the same JSON with every name as
its IRI. A rule that decides something reads `expanded`, which does not depend on the aliases the
peer chose. It never sees the types of an agent, so an agent can change them.

```rust
use controlplane_spi::{rules, DspMessage, Validator};

pub struct Dataspace;

#[rules]
impl Dataspace {
    /// Every participant of this dataspace is a `did:web`.
    #[rule("negotiation.dsp.*", stage = Profile)]
    fn did_web() -> Validator<DspMessage> {
        Validator::new().ensure("peer", "not a did:web", |m: &DspMessage| {
            m.peer.starts_with("did:web:")
        })
    }
}
```

The rules run after those of the agent on what arrived and before anything is loaded; a refusal is
answered as any other, with the name of the package. A rule on a checkpoint that hears no peer
(`*.rpc.*`) stops the boot.

| Checkpoints | |
|---|---|
| `catalog.dsp` | `catalog_request`, `dataset_request` (a GET: its JSON is null) |
| `negotiation.dsp` | `contract_request`, `contract_offer`, `event_accepted`, `event_finalized`, `contract_agreement`, `contract_agreement_verification`, `contract_negotiation_termination` |
| `transfer.dsp` | `transfer_request`, `transfer_start`, `transfer_completion`, `transfer_suspension`, `transfer_termination` |

## Tests

```
cargo test -p controlplane-spi
```

That each agent hands its messages to these rules is in the `http_dsp` tests of its `adapters`.
