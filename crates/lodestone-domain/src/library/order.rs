//! Which source of instructions wins when two disagree.

use serde::{Deserialize, Serialize};

use super::ParseEnumError;

string_enum! {
    /// Where an instruction can come from.
    pub enum InstructionSource {
        /// What the user asks for.
        Request => "request",
        /// Rules for every file, and the main instruction files.
        WorkspaceRules => "workspace_rules",
        /// Rules for certain files.
        ScopedRules => "scoped_rules",
        /// How the files that are edited are written already.
        ModuleConventions => "module_conventions",
        /// What the model would do on its own.
        BestPractice => "best_practice",
        /// What comes with an installed plugin.
        Plugins => "plugins",
    }
}

/// The order until the user changes it: the first one wins.
pub fn default_order() -> Vec<InstructionSource> {
    InstructionSource::ALL.to_vec()
}

/// Whether an order names every source once.
pub fn is_whole_order(order: &[InstructionSource]) -> bool {
    let all = InstructionSource::ALL;
    order.len() == all.len() && all.iter().all(|source| order.contains(source))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_order_names_every_source_once() {
        let mut order = default_order();
        assert!(is_whole_order(&order));
        order.swap(0, 3);
        assert!(is_whole_order(&order));
        order[0] = order[1];
        assert!(!is_whole_order(&order));
        assert!(!is_whole_order(&default_order()[1..]));
    }
}
