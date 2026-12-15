use extensions_macros::operator;

trait OperatorTrait {}
struct LessThan;

#[operator("odrl:lt")]
impl OperatorTrait for LessThan {}

fn main() {}
