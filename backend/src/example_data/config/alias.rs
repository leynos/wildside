//! Alias-spelling supersession for the example-data merge.
//!
//! `ExampleDataSettings` accepts `count` and its `user_count` alias. The
//! layer merge overlays JSON by key, so a lower layer's spelling and a higher
//! layer's other spelling would both survive and Serde would reject the
//! merged document as a duplicate field. This module owns the rule that keeps
//! the manual loader in step with the v0.12.0 derived loader.

use ortho_config::declarative::supersede_alias_spellings;
use serde_json::Value;

/// Remove a lower layer's spelling of the aliased `count` field.
pub(super) fn supersede_count_spelling(buffer: &mut Value, layer: &Value) {
    if let Some(map) = layer.as_object() {
        supersede_alias_spellings(buffer, map, "count", &["user_count"]);
    }
}
