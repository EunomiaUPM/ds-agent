# Control-Plane Extensions (`extensions/control-plane`)

Compile-time packages that check the DSP messages of the peers, depending only on
[`controlplane-spi`](../../crates/spi/controlplane).

A package tags its rules with `#[controlplane_spi::rules]` and
`#[rule("<agent>.dsp.<message>", stage = Profile)]`; each rule returns a `Validator<DspMessage>`.

See [`../README.md`](../README.md#c-control-plane-dsp-rule-extensionscontrol-plane) for a complete example and recompilation instructions.
