# policy-core

What the agents use of policies. What a package, another engine or another store implements is in
[`policy-spi`](../spi/policy); nothing here is meant to be replaced.

## Structure

```
src/
├── compiler/           PolicyCompiler (`OdrlPolicy` to `CompiledPolicy`), its coherence checks and CompiledCache
├── checkpoint/         PolicyStage, the policy stage of a flow, and what a flow tells it (PolicySubjectTrait)
├── governance/         CompiledGovernance, and the gate that asks the catalog what a peer is granted
├── credentials/        How a checkpoint asks for the credentials of a peer, with or without a cache
├── store.rs            PolicyStoreTrait: each agent finds the policies of what it holds
├── target.rs           PolicyTarget: the offer or the agreement that rules
├── codes.rs            PolicyCodes: the `POLICY_*` codes the API and the GUI show
├── vocabulary.rs       CoreVocabulary, the vocabulary of the linked packages
├── agreement_limits.rs How long an agreement may hold
└── setup.rs            FrozenExtensions: what the boot freezes, with the engine the composition picks
```

## Tests

```
cargo test -p policy-core
```
