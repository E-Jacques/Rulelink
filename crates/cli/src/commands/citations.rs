//! What `where` and `explain` both say about the code citing an Identifier.

use rulelink_app::{Location, RuleId, Standing};

/// Why the Identifier is not in use any more, if it is retired.
pub(super) fn retirement(id: &RuleId, standing: &Standing) -> Option<String> {
    if !standing.is_retired() {
        return None;
    }
    Some(match standing {
        Standing::Stored(rule) => format!("{id} is {}: its Identifier is retired", rule.status),
        Standing::RetiredWithoutRule => format!("{id} is retired"),
    })
}

/// Said in place of the locations of a Rule no Annotation cites.
pub(super) fn uncited(id: &RuleId) -> String {
    format!("{id} is not cited by any code")
}

/// `file:line`.
pub(super) fn place(location: &Location) -> String {
    format!("{}:{}", location.path, location.line)
}
