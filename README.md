# envguard

[![CI](https://github.com/dRafaleD/envguard/actions/workflows/ci.yml/badge.svg)](https://github.com/dRafaleD/envguard/actions/workflows/ci.yml)
[![Rust](https://img.shields.io/badge/rust-2021-orange.svg)](https://www.rust-lang.org/)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

A fast, zero-runtime-dependency `.env` and environment variable linter written in Rust. Validate `.env` files or live process environment variables against `.env.example` schemas locally or in CI/CD pipelines.

![envguard demo](assets/demo.svg)

## Features

- **Typed schema annotations in comments:** `@type:int|float|bool|port|url|email|enum(a,b,c)`, `@regex:<pattern>`, `@required`, `@optional`, `@min:N`, `@max:N`, `@secret`
- **Secret redaction:** Variables marked with `@secret` are never leaked in error logs
- **Placeholder detection:** Flags unreplaced values such as `CHANGEME`, `your_api_key_here`, `TODO`
- **Auto-sync (`--fix`):** Appends missing keys from `.env.example` into your `.env` file in one command
- **Schema generator (`--generate`):** Automatically creates a typed `.env.example` from an existing `.env` file with secrets masked
- **CI/CD ready:** Supports `--format text`, `--format json`, and `--format github` (native GitHub Actions annotations)

## Installation

```bash
cargo install --git https://github.com/dRafaleD/envguard
```

Or build locally:

```bash
git clone https://github.com/dRafaleD/envguard.git
cd envguard
cargo build --release
```

## Usage

```bash
# Validate .env against .env.example (default paths)
envguard

# Try with bundled examples
cargo run -- --example examples/.env.example --env examples/.env.good
cargo run -- --example examples/.env.example --env examples/.env.bad

# Strict mode (fail on undocumented variables) + GitHub Actions annotations
envguard --strict --format github

# Validate live process environment variables
envguard --from-env

# Generate a typed .env.example from an existing .env
envguard --env .env --generate > .env.example
```

## Example `.env.example`

```dotenv
# @type:port @min:1024 @max:65535
PORT=8080

# @type:enum(dev,staging,prod)
APP_ENV=dev

# @type:bool
DEBUG=false

# @type:url @required
DATABASE_URL=postgres://user:pass@localhost:5432/mydb

# @required @secret
JWT_SECRET=changeme
```

## Exit Codes

| Code | Meaning |
| --- | --- |
| `0` | Validation passed (no errors) |
| `1` | Validation failed (one or more errors) |
| `2` | File read or CLI argument error |

## License

This project is licensed under the [MIT License](LICENSE).
