#[allow(clippy::module_inception)]
mod optimizer;
mod rule_based_optimizer;

pub use optimizer::Optimizer;
pub use rule_based_optimizer::RuleBasedOptimizer;
