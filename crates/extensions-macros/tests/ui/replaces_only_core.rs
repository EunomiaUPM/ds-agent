use extensions_macros::operator;

trait OperatorTrait {}
struct LessThan;

#[operator("odrl:lt", accepts = Ordered, replaces = billing)]
impl OperatorTrait for LessThan {}

fn main() {}
