mod parser;
mod validator;

use clap::{Parser, ValueEnum};
use colored::*;
use parser::{
    append_missing_keys, generate_schema_from_env, parse_env_file, parse_schema_file, EnvEntry,
    ParsedEnv,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::ExitCode;
use validator::{validate, Severity, ValidationReport};

#[derive(Copy, Clone, PartialEq, Eq, ValueEnum)]
enum OutputFormat {
    Text,
    Json,
    Github,
}

#[derive(Parser)]
#[command(
    name = "envguard",
    version,
    about = "Validate .env files and environment variables against .env.example schemas"
)]
struct Cli {
    /// Path to schema/template file
    #[arg(short = 'x', long, default_value = ".env.example")]
    example: PathBuf,

    /// Path to target .env file
    #[arg(short = 'e', long, default_value = ".env")]
    env: PathBuf,

    /// Validate against current process environment variables instead of a .env file
    #[arg(long)]
    from_env: bool,

    /// Treat undocumented extra variables as errors
    #[arg(short, long)]
    strict: bool,

    /// Output format (text, json, github)
    #[arg(short, long, value_enum, default_value_t = OutputFormat::Text)]
    format: OutputFormat,

    /// Generate a typed .env.example schema from the target .env file and print to stdout
    #[arg(short, long)]
    generate: bool,

    /// Append missing variables from .env.example into the target .env file
    #[arg(long)]
    fix: bool,
}

fn load_process_env(schema_keys: &[String]) -> ParsedEnv {
    let mut map = HashMap::new();
    let mut entries = Vec::new();

    for key in schema_keys {
        if let Ok(val) = std::env::var(key) {
            let entry = EnvEntry {
                key: key.clone(),
                value: val,
                line: 0,
            };
            map.insert(key.clone(), entry.clone());
            entries.push(entry);
        }
    }

    ParsedEnv {
        entries,
        map,
        duplicates: Vec::new(),
    }
}

fn print_text(report: &ValidationReport, target_label: &str) {
    println!(
        "{} Checked {} rule(s) against {}",
        "envguard".bold().cyan(),
        report.total_rules,
        target_label.bold()
    );

    if report.diagnostics.is_empty() {
        println!(
            "{}",
            "✔ All environment variables are valid!".green().bold()
        );
        return;
    }

    println!();
    for diag in &report.diagnostics {
        let badge = match diag.severity {
            Severity::Error => "ERROR".red().bold(),
            Severity::Warning => "WARN ".yellow().bold(),
        };
        let loc = diag
            .line
            .filter(|&l| l > 0)
            .map(|l| format!(" (line {})", l))
            .unwrap_or_default();
        println!(
            "  {} [{}] {}{}",
            badge,
            diag.code.dimmed(),
            diag.message,
            loc.dimmed()
        );
    }

    println!();
    println!(
        "Summary: {} error(s), {} warning(s)",
        report.error_count.to_string().red().bold(),
        report.warning_count.to_string().yellow().bold()
    );
}

fn print_github(report: &ValidationReport, target_file: &str) {
    for diag in &report.diagnostics {
        let level = match diag.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        if let Some(line) = diag.line.filter(|&l| l > 0) {
            println!(
                "::{} file={},line={},title={}::{}",
                level, target_file, line, diag.code, diag.message
            );
        } else {
            println!(
                "::{} file={},title={}::{}",
                level, target_file, diag.code, diag.message
            );
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();

    if cli.generate {
        return match parse_env_file(&cli.env) {
            Ok(env) => {
                print!("{}", generate_schema_from_env(&env));
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("{} {}", "error:".red().bold(), e);
                ExitCode::from(2)
            }
        };
    }

    let schema = match parse_schema_file(&cli.example) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{} {}", "error:".red().bold(), e);
            return ExitCode::from(2);
        }
    };

    let (parsed_env, target_label) = if cli.from_env {
        let keys: Vec<String> = schema.rules.iter().map(|r| r.key.clone()).collect();
        (load_process_env(&keys), "process environment".to_string())
    } else {
        match parse_env_file(&cli.env) {
            Ok(env) => (env, cli.env.display().to_string()),
            Err(e) => {
                eprintln!("{} {}", "error:".red().bold(), e);
                return ExitCode::from(2);
            }
        }
    };

    if cli.fix && !cli.from_env {
        match append_missing_keys(&cli.env, &schema, &parsed_env) {
            Ok(added) if added.is_empty() => {
                println!(
                    "{} No missing variables to append to {}",
                    "envguard".bold().cyan(),
                    cli.env.display()
                );
                return ExitCode::SUCCESS;
            }
            Ok(added) => {
                println!(
                    "{} Appended {} missing variable(s) to {}: {}",
                    "✔".green().bold(),
                    added.len(),
                    cli.env.display(),
                    added.join(", ").bold()
                );
                return ExitCode::SUCCESS;
            }
            Err(e) => {
                eprintln!("{} {}", "error:".red().bold(), e);
                return ExitCode::from(2);
            }
        }
    }

    let report = validate(&schema, &parsed_env, cli.strict);

    match cli.format {
        OutputFormat::Text => print_text(&report, &target_label),
        OutputFormat::Json => {
            if let Ok(json) = serde_json::to_string_pretty(&report) {
                println!("{}", json);
            }
        }
        OutputFormat::Github => print_github(&report, &target_label),
    }

    if report.has_errors() {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}
