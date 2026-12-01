use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub enum ValueType {
    String,
    Int,
    Float,
    Bool,
    Port,
    Url,
    Email,
    Enum(Vec<String>),
}

#[derive(Debug, Clone)]
pub struct VarRule {
    pub key: String,
    pub default_value: String,
    pub value_type: ValueType,
    pub required: bool,
    pub secret: bool,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub regex_pattern: Option<String>,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct EnvEntry {
    pub key: String,
    pub value: String,
    pub line: usize,
}

#[derive(Debug, Default)]
pub struct ParsedEnv {
    pub entries: Vec<EnvEntry>,
    pub map: HashMap<String, EnvEntry>,
    pub duplicates: Vec<(String, usize)>,
}

#[derive(Debug, Default)]
pub struct ParsedSchema {
    pub rules: Vec<VarRule>,
    pub map: HashMap<String, VarRule>,
    pub duplicates: Vec<(String, usize)>,
}

pub fn parse_schema_file(path: &Path) -> Result<ParsedSchema, String> {
    let content = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read schema file '{}': {}", path.display(), e))?;
    Ok(parse_schema_str(&content))
}

pub fn parse_schema_str(content: &str) -> ParsedSchema {
    let mut schema = ParsedSchema::default();
    let mut pending_type: Option<ValueType> = None;
    let mut pending_required: Option<bool> = None;
    let mut pending_secret = false;
    let mut pending_min: Option<f64> = None;
    let mut pending_max: Option<f64> = None;
    let mut pending_regex: Option<String> = None;

    for (idx, raw_line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();

        if line.is_empty() {
            pending_type = None;
            pending_required = None;
            pending_secret = false;
            pending_min = None;
            pending_max = None;
            pending_regex = None;
            continue;
        }

        if let Some(comment) = line.strip_prefix('#') {
            let text = comment.trim();
            parse_directives(
                text,
                &mut pending_type,
                &mut pending_required,
                &mut pending_secret,
                &mut pending_min,
                &mut pending_max,
                &mut pending_regex,
            );
            continue;
        }

        if let Some((key, val)) = split_kv(line) {
            let inferred_type = pending_type.take().unwrap_or(ValueType::String);
            let required = pending_required.take().unwrap_or(true);
            let rule = VarRule {
                key: key.clone(),
                default_value: val,
                value_type: inferred_type,
                required,
                secret: pending_secret,
                min: pending_min.take(),
                max: pending_max.take(),
                regex_pattern: pending_regex.take(),
                line: line_no,
            };
            pending_secret = false;

            match schema.map.entry(key.clone()) {
                Entry::Occupied(_) => schema.duplicates.push((key, line_no)),
                Entry::Vacant(slot) => {
                    slot.insert(rule.clone());
                }
            }
            schema.rules.push(rule);
        }
    }

    schema
}

pub fn parse_env_file(path: &Path) -> Result<ParsedEnv, String> {
    let content = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read env file '{}': {}", path.display(), e))?;
    Ok(parse_env_str(&content))
}

pub fn parse_env_str(content: &str) -> ParsedEnv {
    let mut parsed = ParsedEnv::default();

    for (idx, raw_line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        if let Some((key, val)) = split_kv(line) {
            let entry = EnvEntry {
                key: key.clone(),
                value: val,
                line: line_no,
            };
            if parsed.map.contains_key(&key) {
                parsed.duplicates.push((key.clone(), line_no));
            }
            parsed.map.insert(key, entry.clone());
            parsed.entries.push(entry);
        }
    }

    parsed
}

pub fn append_missing_keys(
    env_path: &Path,
    schema: &ParsedSchema,
    env: &ParsedEnv,
) -> Result<Vec<String>, String> {
    use std::fs::OpenOptions;
    use std::io::Write;

    let missing: Vec<&VarRule> = schema
        .rules
        .iter()
        .filter(|r| !env.map.contains_key(&r.key))
        .collect();

    if missing.is_empty() {
        return Ok(Vec::new());
    }

    let existing = fs::read_to_string(env_path).unwrap_or_default();
    let needs_leading_newline = !existing.is_empty() && !existing.ends_with('\n');

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(env_path)
        .map_err(|e| format!("Failed to open '{}' for writing: {}", env_path.display(), e))?;

    if needs_leading_newline {
        writeln!(file).map_err(|e| format!("Write error: {}", e))?;
    }
    writeln!(file, "\n# Added by envguard --fix").map_err(|e| format!("Write error: {}", e))?;

    let mut added = Vec::new();
    for rule in missing {
        writeln!(file, "{}={}", rule.key, rule.default_value)
            .map_err(|e| format!("Write error: {}", e))?;
        added.push(rule.key.clone());
    }

    Ok(added)
}

pub fn generate_schema_from_env(env: &ParsedEnv) -> String {
    let mut out = String::from("# Generated by envguard --generate\n\n");
    for entry in &env.entries {
        let key_upper = entry.key.to_uppercase();
        let is_secret = key_upper.contains("SECRET")
            || key_upper.contains("TOKEN")
            || key_upper.contains("PASSWORD")
            || key_upper.contains("PASSWD")
            || key_upper.contains("API_KEY")
            || key_upper.contains("PRIVATE_KEY");

        let inferred = infer_type_from_entry(&entry.key, &entry.value);
        let mut directives = vec![format!("@type:{}", inferred)];
        if entry.value.trim().is_empty() {
            directives.push("@optional".to_string());
        } else {
            directives.push("@required".to_string());
        }
        if is_secret {
            directives.push("@secret".to_string());
        }

        out.push_str(&format!("# {}\n", directives.join(" ")));
        let sample_val = if is_secret {
            "changeme".to_string()
        } else {
            entry.value.clone()
        };
        out.push_str(&format!("{}={}\n\n", entry.key, sample_val));
    }
    out
}

fn infer_type_from_entry(key: &str, val: &str) -> &'static str {
    let v = val.trim();
    if v.is_empty() {
        return "string";
    }
    let key_upper = key.to_uppercase();
    if key_upper.ends_with("PORT") && v.parse::<u16>().is_ok_and(|p| p > 0) {
        return "port";
    }
    if matches!(v.to_lowercase().as_str(), "true" | "false") {
        return "bool";
    }
    if v.parse::<i64>().is_ok() {
        return "int";
    }
    if v.parse::<f64>().is_ok() {
        return "float";
    }
    if v.contains("://") {
        return "url";
    }
    let email_parts: Vec<&str> = v.split('@').collect();
    if email_parts.len() == 2 && !email_parts[0].is_empty() && email_parts[1].contains('.') {
        return "email";
    }
    "string"
}

fn split_kv(line: &str) -> Option<(String, String)> {
    let cleaned = line.strip_prefix("export ").unwrap_or(line).trim();
    let eq_pos = cleaned.find('=')?;
    let key = cleaned[..eq_pos].trim().to_string();
    if key.is_empty() {
        return None;
    }

    let raw_val = cleaned[eq_pos + 1..].trim();
    let val = unquote_value(raw_val);
    Some((key, val))
}

fn unquote_value(raw: &str) -> String {
    if raw.len() >= 2
        && ((raw.starts_with('"') && raw.ends_with('"'))
            || (raw.starts_with('\'') && raw.ends_with('\'')))
    {
        return raw[1..raw.len() - 1].to_string();
    }

    // Strip inline comments for unquoted values (e.g., PORT=8080 # server port)
    if let Some(pos) = raw.find(" #") {
        return raw[..pos].trim().to_string();
    }

    raw.to_string()
}

fn parse_directives(
    text: &str,
    pending_type: &mut Option<ValueType>,
    pending_required: &mut Option<bool>,
    pending_secret: &mut bool,
    pending_min: &mut Option<f64>,
    pending_max: &mut Option<f64>,
    pending_regex: &mut Option<String>,
) {
    for token in text.split_whitespace() {
        if let Some(rest) = token.strip_prefix("@type:") {
            *pending_type = Some(parse_type_spec(rest));
        } else if token == "@required" {
            *pending_required = Some(true);
        } else if token == "@optional" {
            *pending_required = Some(false);
        } else if token == "@secret" {
            *pending_secret = true;
        } else if let Some(rest) = token.strip_prefix("@min:") {
            if let Ok(v) = rest.parse::<f64>() {
                *pending_min = Some(v);
            }
        } else if let Some(rest) = token.strip_prefix("@max:") {
            if let Ok(v) = rest.parse::<f64>() {
                *pending_max = Some(v);
            }
        } else if let Some(rest) = token.strip_prefix("@regex:") {
            if !rest.is_empty() {
                *pending_regex = Some(rest.to_string());
            }
        }
    }
}

fn parse_type_spec(spec: &str) -> ValueType {
    let lower = spec.to_lowercase();
    if let Some(inner) = spec.strip_prefix("enum(").and_then(|s| s.strip_suffix(')')) {
        let variants = inner
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        return ValueType::Enum(variants);
    }

    match lower.as_str() {
        "int" | "integer" => ValueType::Int,
        "float" | "number" => ValueType::Float,
        "bool" | "boolean" => ValueType::Bool,
        "port" => ValueType::Port,
        "url" | "uri" => ValueType::Url,
        "email" => ValueType::Email,
        _ => ValueType::String,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_schema_directives() {
        let input = r#"
# @type:port @required @min:1024 @max:65535
PORT=8080

# @type:enum(dev,staging,prod)
APP_ENV=dev

# @optional @secret
API_KEY=
"#;
        let schema = parse_schema_str(input);
        assert_eq!(schema.rules.len(), 3);
        assert_eq!(schema.rules[0].value_type, ValueType::Port);
        assert_eq!(schema.rules[0].min, Some(1024.0));
        assert_eq!(schema.rules[0].max, Some(65535.0));
        assert_eq!(
            schema.rules[1].value_type,
            ValueType::Enum(vec![
                "dev".to_string(),
                "staging".to_string(),
                "prod".to_string()
            ])
        );
        assert!(!schema.rules[2].required);
        assert!(schema.rules[2].secret);
    }

    #[test]
    fn detects_duplicate_keys() {
        let env = parse_env_str("PORT=3000\nPORT=4000\n");
        assert_eq!(env.duplicates.len(), 1);
        assert_eq!(env.duplicates[0].0, "PORT");
        assert_eq!(env.duplicates[0].1, 2);
    }
}
