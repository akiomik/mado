//! `pkg/json-schema/mado.json` is written by hand, and the README hands it to
//! whoever writes a `mado.toml`. These tests hold it against what mado reads.

use std::fs;

use mado::Config;
use miette::Context as _;
use miette::IntoDiagnostic as _;
use miette::Result;
use pretty_assertions::assert_eq;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

fn schema() -> Result<Value> {
    let text = fs::read_to_string("pkg/json-schema/mado.json").into_diagnostic()?;
    serde_json::from_str(&text).into_diagnostic()
}

fn properties(schema: &Value) -> Result<&Map<String, Value>> {
    schema
        .get("properties")
        .and_then(Value::as_object)
        .wrap_err("a table in the schema has no properties")
}

/// The configuration that is left when everything takes its default.
fn defaults(schema: &Value) -> Result<Value> {
    if let Some(default) = schema.get("default") {
        return Ok(default.clone());
    }

    properties(schema)?
        .iter()
        .map(|(key, property)| {
            let value = defaults(property).wrap_err_with(|| format!("no default for `{key}`"))?;
            Ok((key.clone(), value))
        })
        .collect::<Result<Map<_, _>>>()
        .map(Value::Object)
}

/// Every choice the schema offers, as the configuration that makes it alone.
fn choices(schema: &Value) -> Vec<Value> {
    if let Some(choices) = schema.get("enum").and_then(Value::as_array) {
        return choices.clone();
    }

    if let Some(items) = schema.get("items") {
        return choices(items)
            .into_iter()
            .map(|item| json!([item]))
            .collect();
    }

    properties(schema)
        .into_iter()
        .flatten()
        .flat_map(|(key, property)| {
            choices(property)
                .into_iter()
                .map(|choice| json!({ key: choice }))
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn names_every_key_and_its_default() -> Result<()> {
    let actual = defaults(&schema()?)?;
    let expected = serde_json::to_value(Config::default()).into_diagnostic()?;
    assert_eq!(actual, expected);
    Ok(())
}

#[test]
fn offers_only_choices_that_load() -> Result<()> {
    let choices = choices(&schema()?);
    assert!(!choices.is_empty());
    for choice in choices {
        serde_json::from_value::<Config>(choice.clone())
            .into_diagnostic()
            .wrap_err_with(|| choice.to_string())?;
    }
    Ok(())
}
