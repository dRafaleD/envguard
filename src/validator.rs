use crate::parser::{EnvEntry, ParsedEnv, ParsedSchema, ValueType, VarRule};
use regex::Regex;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Serialize)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: String,
    pub key: String,
    pub line: Option<usize>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ValidationReport {
    pub total_rules: usize,
    pub error_count: usize,
    pub warning_count: usize,
    pub diagnostics: Vec<Diagnostic>,
}

impl ValidationReport {
    pub fn has_errors(&self) -> bool {
        self.error_count > 0
    }
}

pub fn validate(schema: &ParsedSchema, env: &ParsedEnv, strict: bool) -> ValidationReport {
    let mut diagnostics = Vec::new();

    for (key, line) in &schema.duplicates {
        diagnostics.push(Diagnostic {
            severity: Severity::Warning,
            code: "DUPLICATE_SCHEMA_KEY".to_string(),
            key: key.clone(),
            line: Some(*line),
            message: format!("Duplicate key '{}' in schema file", key),
        });
    }

    for (key, line) in &env.duplicates {
        diagnostics.push(Diagnostic {
            severity: Severity::Error,
            code: "DUPLICATE_ENV_KEY".to_string(),
            key: key.clone(),
            line: Some(*line),
            message: format!("Duplicate key '{}' defined multiple times", key),
        });
    }

    for rule in &schema.rules {
        match env.map.get(&rule.key) {
            None => {
                if rule.required {
                    diagnostics.push(Diagnostic {
                        severity: Severity::Error,
                        code: "MISSING_REQUIRED".to_string(),
                        key: rule.key.clone(),
                        line: None,
                        message: format!(
                            "Missing required variable '{}' (defined at schema line {})",
                            rule.key, rule.line
                        ),
                    });
                }
            }
            Some(entry) => {
                validate_entry(rule, entry, &mut diagnostics);
            }
        }
    }

    for entry in &env.entries {
        if !schema.map.contains_key(&entry.key) {
            diagnostics.push(Diagnostic {
                severity: if strict {
                    Severity::Error
                } else {
                    Severity::Warning
                },
                code: "UNDOCUMENTED_VAR".to_string(),
                key: entry.key.clone(),
                line: Some(entry.line),
                message: format!("Variable '{}' is not documented in schema file", entry.key),
            });
        }
    }

    let error_count = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    let warning_count = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Warning)
        .count();

    ValidationReport {
        total_rules: schema.rules.len(),
        error_count,
        warning_count,
        diagnostics,
    }
}

fn validate_entry(rule: &VarRule, entry: &EnvEntry, diagnostics: &mut Vec<Diagnostic>) {
    let val = entry.value.trim();

    if val.is_empty() {
        if rule.required {
            diagnostics.push(Diagnostic {
                severity: Severity::Error,
                code: "EMPTY_REQUIRED".to_string(),
                key: rule.key.clone(),
                line: Some(entry.line),
                message: format!("Required variable '{}' has an empty value", rule.key),
            });
        }
        return;
    }

    if is_placeholder(val) {
        diagnostics.push(Diagnostic {
            severity: Severity::Warning,
            code: "PLACEHOLDER_VALUE".to_string(),
            key: rule.key.clone(),
            line: Some(entry.line),
            message: format!(
                "Variable '{}' looks like an unreplaced placeholder",
                rule.key
            ),
        });
    }

    let display_val = if rule.secret {
        "<redacted>".to_string()
    } else {
        format!("'{}'", val)
    };

    match &rule.value_type {
        ValueType::String => {}
        ValueType::Int => match val.parse::<i64>() {
            Ok(n) => check_bounds(rule, n as f64, entry.line, diagnostics),
            Err(_) => diagnostics.push(Diagnostic {
                severity: Severity::Error,
                code: "INVALID_TYPE".to_string(),
                key: rule.key.clone(),
                line: Some(entry.line),
                message: format!("Expected integer for '{}', got {}", rule.key, display_val),
            }),
        },
        ValueType::Float => match val.parse::<f64>() {
            Ok(n) => check_bounds(rule, n, entry.line, diagnostics),
            Err(_) => diagnostics.push(Diagnostic {
                severity: Severity::Error,
                code: "INVALID_TYPE".to_string(),
                key: rule.key.clone(),
                line: Some(entry.line),
                message: format!("Expected float for '{}', got {}", rule.key, display_val),
            }),
        },
        ValueType::Bool => {
            let lower = val.to_lowercase();
            if !matches!(lower.as_str(), "true" | "false" | "1" | "0" | "yes" | "no") {
                diagnostics.push(Diagnostic {
                    severity: Severity::Error,
                    code: "INVALID_TYPE".to_string(),
                    key: rule.key.clone(),
                    line: Some(entry.line),
                    message: format!(
                        "Expected boolean (true/false/1/0) for '{}', got {}",
                        rule.key, display_val
                    ),
                });
            }
        }
        ValueType::Port => match val.parse::<u16>() {
            Ok(p) if p > 0 => check_bounds(rule, p as f64, entry.line, diagnostics),
            _ => diagnostics.push(Diagnostic {
                severity: Severity::Error,
                code: "INVALID_TYPE".to_string(),
                key: rule.key.clone(),
                line: Some(entry.line),
                message: format!(
                    "Expected valid port (1-65535) for '{}', got {}",
                    rule.key, display_val
                ),
            }),
        },
        ValueType::Url => {
            let valid =
                val.contains("://") && val.split("://").nth(1).is_some_and(|rest| !rest.is_empty());
            if !valid {
                diagnostics.push(Diagnostic {
                    severity: Severity::Error,
                    code: "INVALID_TYPE".to_string(),
                    key: rule.key.clone(),
                    line: Some(entry.line),
                    message: format!("Expected valid URL for '{}', got {}", rule.key, display_val),
                });
            }
        }
        ValueType::Email => {
            let parts: Vec<&str> = val.split('@').collect();
            let valid = parts.len() == 2
                && !parts[0].is_empty()
                && parts[1].contains('.')
                && !parts[1].starts_with('.')
                && !parts[1].ends_with('.');
            if !valid {
                diagnostics.push(Diagnostic {
                    severity: Severity::Error,
                    code: "INVALID_TYPE".to_string(),
                    key: rule.key.clone(),
                    line: Some(entry.line),
                    message: format!(
                        "Expected valid email for '{}', got {}",
                        rule.key, display_val
                    ),
                });
            }
        }
        ValueType::Enum(allowed) => {
            if !allowed.iter().any(|a| a == val) {
                diagnostics.push(Diagnostic {
                    severity: Severity::Error,
                    code: "INVALID_ENUM".to_string(),
                    key: rule.key.clone(),
                    line: Some(entry.line),
                    message: format!(
                        "Invalid value {} for '{}'. Allowed: [{}]",
                        display_val,
                        rule.key,
                        allowed.join(", ")
                    ),
                });
            }
        }
    }

    if let Some(pattern) = &rule.regex_pattern {
        match Regex::new(pattern) {
            Ok(re) => {
                if !re.is_match(val) {
                    diagnostics.push(Diagnostic {
                        severity: Severity::Error,
                        code: "REGEX_MISMATCH".to_string(),
                        key: rule.key.clone(),
                        line: Some(entry.line),
                        message: format!(
                            "Value {} for '{}' does not match pattern /{}/",
                            display_val, rule.key, pattern
                        ),
                    });
                }
            }
            Err(err) => {
                diagnostics.push(Diagnostic {
                    severity: Severity::Error,
                    code: "INVALID_SCHEMA_REGEX".to_string(),
                    key: rule.key.clone(),
                    line: Some(rule.line),
                    message: format!(
                        "Invalid regex '{}' in schema for '{}': {}",
                        pattern, rule.key, err
                    ),
                });
            }
        }
    }
}

fn check_bounds(rule: &VarRule, val: f64, line: usize, diagnostics: &mut Vec<Diagnostic>) {
    if let Some(min) = rule.min {
        if val < min {
            diagnostics.push(Diagnostic {
                severity: Severity::Error,
                code: "OUT_OF_RANGE".to_string(),
                key: rule.key.clone(),
                line: Some(line),
                message: format!("Value {} for '{}' is below minimum {}", val, rule.key, min),
            });
        }
    }
    if let Some(max) = rule.max {
        if val > max {
            diagnostics.push(Diagnostic {
                severity: Severity::Error,
                code: "OUT_OF_RANGE".to_string(),
                key: rule.key.clone(),
                line: Some(line),
                message: format!("Value {} for '{}' exceeds maximum {}", val, rule.key, max),
            });
        }
    }
}

fn is_placeholder(val: &str) -> bool {
    let lower = val.to_lowercase();
    lower.contains("changeme")
        || lower.contains("replace_me")
        || lower.contains("your_")
        || lower == "todo"
        || lower == "xxx"
        || (lower.starts_with('<') && lower.ends_with('>'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{parse_env_str, parse_schema_str};

    #[test]
    fn validates_good_env() {
        let schema = parse_schema_str(
            "# @type:port\nPORT=8080\n# @type:bool\nDEBUG=false\n# @type:url\nDATABASE_URL=postgres://localhost/db\n",
        );
        let env = parse_env_str("PORT=3000\nDEBUG=true\nDATABASE_URL=postgres://localhost/app\n");
        let report = validate(&schema, &env, false);
        assert_eq!(report.error_count, 0);
        assert_eq!(report.warning_count, 0);
    }

    #[test]
    fn catches_missing_and_invalid_types() {
        let schema = parse_schema_str(
            "# @type:port\nPORT=8080\n# @type:enum(dev,prod)\nAPP_ENV=dev\n# @required\nSECRET_KEY=\n",
        );
        let env = parse_env_str("PORT=not_a_port\nAPP_ENV=qa\nEXTRA_VAR=1\n");
        let report = validate(&schema, &env, false);
        assert_eq!(report.error_count, 3); // PORT, APP_ENV, MISSING SECRET_KEY
        assert_eq!(report.warning_count, 1); // EXTRA_VAR
    }

    #[test]
    fn strict_mode_treats_undocumented_as_error() {
        let schema = parse_schema_str("PORT=8080\n");
        let env = parse_env_str("PORT=8080\nUNKNOWN=foo\n");
        let report = validate(&schema, &env, true);
        assert_eq!(report.error_count, 1);
    }

    #[test]
    fn validates_regex_directive() {
        let schema = parse_schema_str("# @regex:^sk_[a-z0-9]{6,}$ @secret\nAPI_KEY=sk_123456\n");
        let ok_env = parse_env_str("API_KEY=sk_abc12345\n");
        assert_eq!(validate(&schema, &ok_env, false).error_count, 0);

        let bad_env = parse_env_str("API_KEY=pk_invalid\n");
        let report = validate(&schema, &bad_env, false);
        assert_eq!(report.error_count, 1);
        assert_eq!(report.diagnostics[0].code, "REGEX_MISMATCH");
        assert!(report.diagnostics[0].message.contains("<redacted>"));
    }
}
