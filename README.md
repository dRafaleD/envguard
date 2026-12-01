# envguard

A fast, zero-runtime-dependency `.env` and environment variable linter written in Rust. Compare `.env.example` schemas against `.env` files or live process environment variables locally or in CI/CD pipelines.

## Features

- **Schema annotations in comments:** `@type:int|float|bool|port|url|email|enum(a,b,c)`, `@required`, `@optional`, `@min:N`, `@max:N`, `@secret`
- **Secret redaction:** Variables marked with `@secret` are never printed in error messages
- **Placeholder detection:** Warns on unreplaced values like `CHANGEME`, `your_api_key_here`, `TODO`
- **Duplicate & undocumented key checks:** Flags duplicates and optionally fails on undocumented variables (`--strict`)
- **CI/CD ready:** Supports `--format text`, `--format json`, and `--format github` (GitHub Actions annotations)

## Quick Start

```bash
cargo build --release

# Validate against sample files
cargo run -- --example examples/.env.example --env examples/.env.good
cargo run -- --example examples/.env.example --env examples/.env.bad

# Strict mode with GitHub Actions output
cargo run -- --example examples/.env.example --env examples/.env.bad --strict --format github

# Validate process environment variables
cargo run -- --example examples/.env.example --from-env

# Generate a typed .env.example schema from an existing .env file
cargo run -- --env examples/.env.good --generate > .env.example
```

## Example `.env.example`

```dotenv
# @type:port @min:1024 @max:65535
PORT=8080

# @type:enum(dev,staging,prod)
APP_ENV=dev

# @type:url @required
DATABASE_URL=postgres://user:pass@localhost:5432/mydb

# @required @secret
JWT_SECRET=changeme
```

## Exit Codes

- `0` — Validation passed (no errors)
- `1` — Validation failed (one or more errors)
- `2` — File read or CLI error
