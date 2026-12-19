# Control-Plane Extensions (`extensions/control-plane`)

Compile-time Dataspace Protocol (DSP) flow validation extensions depending on [`crates/common`](../../crates/common).

Packages in this directory attach staged validation rules (`Shape`, `Integrity`, `Domain`, `Profile`)
to DSP protocol checkpoints via `#[common::extensions::rules]` and `#[common::extensions::rule("<checkpoint>", stage = ...)]`.

See [`../README.md`](../README.md#c-control-plane-dsp-rule-extensionscontrol-plane) for a complete example and recompilation instructions.
