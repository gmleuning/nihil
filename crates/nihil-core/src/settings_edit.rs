//! Changes single settings in the text of `settings.toml`, keeping everything else (comments,
//! order, spacing) as it was. The settings page uses this, so the file stays the place where
//! settings live and stays readable after the page has changed it.

use crate::settings::MenuDef;
use toml_edit::{value, Array, ArrayOfTables, DocumentMut, Item, Table};

/// A setting's new value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Str(String),
    Float(f64),
    Int(i64),
    Bool(bool),
    List(Vec<String>),
}

fn parse(text: &str) -> Result<DocumentMut, String> {
    text.parse::<DocumentMut>().map_err(|e| e.to_string())
}

/// Sets `table.key` (a dotted table path such as `theme` or `editor`) to `v`.
pub fn set(text: &str, table: &str, key: &str, v: Value) -> Result<String, String> {
    let mut doc = parse(text)?;
    let mut t: &mut Table = doc.as_table_mut();
    for part in table.split('.').filter(|p| !p.is_empty()) {
        if !t.contains_key(part) {
            t.insert(part, Item::Table(Table::new()));
        }
        t = t[part]
            .as_table_mut()
            .ok_or_else(|| format!("[{table}] is not a table"))?;
    }
    let new = match v {
        Value::Str(s) => value(s),
        Value::Float(f) => {
            if f.fract() == 0.0 && f.abs() < 1e9 {
                value(f as i64)
            } else {
                value(f)
            }
        }
        Value::Int(i) => value(i),
        Value::Bool(b) => value(b),
        Value::List(items) => {
            let mut a = Array::new();
            for i in items {
                a.push(i);
            }
            value(a)
        }
    };
    match t.get_mut(key) {
        // Keep the comment after the value, if there is one.
        Some(Item::Value(old)) => {
            let suffix = old.decor().suffix().cloned();
            let prefix = old.decor().prefix().cloned();
            *old = new.into_value().unwrap();
            if let Some(s) = suffix {
                old.decor_mut().set_suffix(s);
            }
            if let Some(p) = prefix {
                old.decor_mut().set_prefix(p);
            }
        }
        _ => {
            t.insert(key, new);
        }
    }
    Ok(doc.to_string())
}

/// Replaces the dropdown menus.
pub fn set_menus(text: &str, menus: &[MenuDef]) -> Result<String, String> {
    let mut doc = parse(text)?;
    // Keep the comments written above the first [[menus]].
    let prefix = doc
        .get("menus")
        .and_then(|m| m.as_array_of_tables())
        .and_then(|a| a.get(0))
        .and_then(|t| t.decor().prefix().cloned());
    let position = doc
        .get("menus")
        .and_then(|m| m.as_array_of_tables())
        .and_then(|a| a.get(0))
        .and_then(|t| t.position());
    doc.remove("menus");
    if menus.is_empty() {
        doc.insert("menus", value(Array::new()));
    } else {
        let mut aot = ArrayOfTables::new();
        for (i, m) in menus.iter().enumerate() {
            let mut t = Table::new();
            t.insert("name", value(m.name.clone()));
            let mut a = Array::new();
            for id in &m.items {
                a.push(id.as_str());
            }
            t.insert("items", value(a));
            if i == 0 {
                if let Some(p) = &prefix {
                    t.decor_mut().set_prefix(p.clone());
                }
                if let Some(pos) = position {
                    t.set_position(Some(pos));
                }
            } else if let Some(pos) = position {
                t.set_position(Some(pos + i as isize));
            }
            aot.push(t);
        }
        doc.insert("menus", Item::ArrayOfTables(aot));
    }
    Ok(doc.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{default_settings_text, Settings};

    #[test]
    fn changes_one_value_and_keeps_comments() {
        let t = default_settings_text();
        let out = set(&t, "editor", "font_size", Value::Float(13.0)).unwrap();
        assert_eq!(Settings::parse(&out).unwrap().editor.font_size, 13.0);
        assert!(out.contains("# Sizes are in points."));
        assert_eq!(out.lines().count(), t.lines().count());
        let out = set(&out, "theme", "mode", Value::Str("dark".into())).unwrap();
        assert_eq!(Settings::parse(&out).unwrap().theme.mode, "dark");
        let out = set(&out, "toolbar", "buttons", Value::List(vec!["bold".into()])).unwrap();
        assert_eq!(Settings::parse(&out).unwrap().toolbar.buttons, vec!["bold".to_string()]);
    }

    #[test]
    fn adds_missing_tables_and_keys() {
        let out = set("", "interface", "font", Value::Str("Arial".into())).unwrap();
        assert_eq!(Settings::parse(&out).unwrap().interface.font, "Arial");
    }

    #[test]
    fn replaces_menus() {
        let t = default_settings_text();
        let m = vec![MenuDef {
            name: "Mine".into(),
            items: vec!["save".into(), "-".into(), "bold".into()],
        }];
        let out = set_menus(&t, &m).unwrap();
        let s = Settings::parse(&out).unwrap();
        assert_eq!(s.menus, m);
        assert!(out.contains("Every action that is not in one of these menus"));
        let out = set_menus(&out, &[]).unwrap();
        assert!(Settings::parse(&out).unwrap().menus.is_empty());
        let out = set_menus(&out, &m).unwrap();
        assert_eq!(Settings::parse(&out).unwrap().menus, m);
    }
}
