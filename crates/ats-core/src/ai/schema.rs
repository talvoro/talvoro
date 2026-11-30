//! JSON Schema validation of structured output.

use std::fmt;
use std::sync::Arc;

use serde_json::Value;

/// A compiled JSON Schema. Cheap to clone.
#[derive(Clone)]
pub struct JsonSchema {
    value: Arc<Value>,
    validator: Arc<jsonschema::Validator>,
}

/// The schema itself is not a valid JSON Schema, or it references a remote document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the JSON Schema is invalid")]
pub struct InvalidSchema;

/// The most violations listed in a repair attempt.
const MAX_VIOLATIONS: usize = 10;

impl JsonSchema {
    pub fn new(value: Value) -> Result<Self, InvalidSchema> {
        let validator = jsonschema::validator_for(&value).map_err(|_| InvalidSchema)?;
        Ok(Self {
            value: Arc::new(value),
            validator: Arc::new(validator),
        })
    }

    /// The schema document, for adapters that pass it to the provider.
    pub fn value(&self) -> &Value {
        &self.value
    }

    pub fn is_valid(&self, instance: &Value) -> bool {
        self.validator.is_valid(instance)
    }

    /// Describes why `instance` is invalid, for the repair attempt. Empty when it is valid.
    ///
    /// Each line names only the schema keyword that failed (its location in our own schema),
    /// never a value or a key taken from the answer: the notes go into the trusted
    /// instructions, so no model output may reach them.
    pub fn violations(&self, instance: &Value) -> Vec<String> {
        let Err(errors) = self.validator.validate(instance) else {
            return Vec::new();
        };
        let mut lines: Vec<String> = errors
            .map(|error| {
                let location = error.schema_path.to_string();
                format!("- the value checked by the schema keyword at \"{location}\" is invalid")
            })
            .collect();
        lines.sort();
        lines.dedup();
        lines.truncate(MAX_VIOLATIONS);
        lines
    }
}

impl fmt::Debug for JsonSchema {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("JsonSchema").field(&self.value).finish()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn violations_name_schema_locations_and_never_echo_the_answer() {
        let schema = JsonSchema::new(json!({
            "type": "object",
            "required": ["age"],
            "properties": {"age": {"type": "integer"}},
            "additionalProperties": false
        }))
        .unwrap();
        assert!(schema.violations(&json!({"age": 3})).is_empty());
        let lines = schema.violations(&json!({"age": "PLANTED-VALUE", "PLANTED-KEY": 1}));
        assert!(!lines.is_empty());
        for line in &lines {
            assert!(!line.contains("PLANTED"), "{line}");
        }
        assert!(
            lines.iter().any(|l| l.contains("/properties/age/type")),
            "{lines:?}"
        );
    }

    #[test]
    fn rejects_an_invalid_schema() {
        assert_eq!(
            JsonSchema::new(json!({"type": "no-such-type"})).err(),
            Some(InvalidSchema)
        );
    }
}
