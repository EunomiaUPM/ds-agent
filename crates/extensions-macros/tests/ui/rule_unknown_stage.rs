use extensions_macros::rule;

#[rule("transfer.dsp.transfer_request", stage = Policy)]
fn domain() -> u32 {
    0
}

fn main() {}
