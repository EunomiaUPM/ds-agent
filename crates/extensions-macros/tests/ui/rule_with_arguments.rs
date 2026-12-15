use extensions_macros::rule;

#[rule("transfer.dsp.transfer_request", stage = Domain)]
fn domain(n: u32) -> u32 {
    n
}

fn main() {}
