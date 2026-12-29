//! Tables of parts that differ only in some numbers: gears, belts, spacers, shafts. One entry of `families.json` has the
//! fields of a component and its rows; `"$teeth"` is a value of the row and `"{teeth}"` in a text writes it.

use crate::library::Component;
use serde::Deserialize;
use serde_json::{Map, Value};

#[derive(Deserialize)]
struct Family {
    /// Like a component
    #[serde(flatten)]
    fields: Map<String, Value>,
    columns: Vec<String>,
    rows: Vec<Vec<Value>>,
}

fn written(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        v => v.to_string(),
    }
}

/// `None` when the row has no value for it, so the field is left out
fn filled(v: &Value, columns: &[String], row: &[Value]) -> Option<Value> {
    let cell = |name: &str| columns.iter().position(|c| c == name).and_then(|i| row.get(i)).filter(|v| !v.is_null());
    Some(match v {
        Value::String(s) => match s.strip_prefix('$') {
            Some(name) => cell(name)?.clone(),
            None => {
                let mut out = s.clone();
                for (name, v) in columns.iter().zip(row) {
                    if out.contains('{') {
                        out = out.replace(&format!("{{{name}}}"), &written(v));
                    }
                }
                Value::String(out)
            }
        },
        Value::Array(list) => Value::Array(list.iter().map(|v| filled(v, columns, row)).collect::<Option<_>>()?),
        Value::Object(map) => Value::Object(map.iter().filter_map(|(k, v)| Some((k.clone(), filled(v, columns, row)?))).collect()),
        v => v.clone(),
    })
}

pub(crate) fn read(text: &str) -> Result<Vec<Component>, String> {
    let list: Vec<Family> = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(list.iter().map(|f| f.rows.len()).sum());
    for f in list {
        let fields = Value::Object(f.fields);
        for row in &f.rows {
            if row.len() != f.columns.len() {
                return Err(format!("a row of {} has {} values for {} columns", fields["name"], row.len(), f.columns.len()));
            }
            let c = filled(&fields, &f.columns, row).unwrap_or_default();
            out.push(serde_json::from_value(c).map_err(|e| format!("{}: {e}", fields["name"]))?);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_fills_the_fields_and_an_empty_value_leaves_them_out() {
        let text = r#"[{ "id": "x-{teeth}", "name": "Gear {teeth}T", "category": "gear", "status": "verified", "massKg": "$mass", "specs": { "teeth": "$teeth", "wide": "$wide" },
            "columns": ["teeth", "mass", "wide"], "rows": [[20, 0.05, null], [40, null, 3]] }]"#;
        let all = read(text).unwrap();
        assert_eq!((&*all[0].id, &*all[1].name, all[0].mass_kg, all[1].mass_kg), ("x-20", "Gear 40T", Some(0.05), None));
        assert!(!all[0].specs.contains_key("wide") && all[1].specs["wide"] == 3);
        assert!(read(&text.replace(", null]", "]")).is_err());
    }
}
