//! What `where`, `explain` and `context` say about the code citing an Identifier.

use rulelink_app::{Location, Rule, RuleId, Standing};

/// Why the Identifier is not in use any more, if it is retired.
pub(super) fn retirement(id: &RuleId, standing: &Standing) -> Option<String> {
    match standing {
        Standing::Stored(rule) => retired_rule(rule),
        Standing::RetiredWithoutRule => Some(format!("{id} is retired")),
    }
}

/// Why the Identifier of `rule` is not in use any more, if its status retires it.
pub(super) fn retired_rule(rule: &Rule) -> Option<String> {
    rule.status
        .retires_identifier()
        .then(|| format!("{} is {}: its Identifier is retired", rule.id, rule.status))
}

/// Said in place of the locations of a Rule no Annotation cites.
pub(super) fn uncited(id: &RuleId) -> String {
    format!("{id} is not cited by any code")
}

/// `file:line`.
pub(super) fn place(location: &Location) -> String {
    format!("{}:{}", location.path, location.line)
}
