# Telebot Manager

A single-binary, full-Rust platform for running a fleet of Telegram content bots, built on
[Laravel for Rust](https://laravel.com/rust/docs) (Axum + Tokio) with a session-authenticated,
server-rendered admin panel (Laravel Rust views + MiniJinja, RTL Persian UI).
**There is no PHP anywhere in this codebase.**

The platform operates ten Telegram bots across six module families:

| Module family | Bots | What it does |
| --- | --- | --- |
| `referral` | B1 | Welcome messages with membership pricing, referral tracking and weekly credit sweeps |
| `announcement` | B2, B3 | Recurring announcement rules with per-bot templates |
| `subscription` | B4 | Manual payment approval, subscription periods, expiry sweeps |
| `fanout` | B5 | Batched channel + DM broadcasts with progress tracking |
| `content_feed` | B6, B7, B8 | Scheduled content publishing to channels |
| `phone_support` | B9, B10 | Support ticket intake and admin-relay replies |

The full product and migration specification lives in [docs/phased-plan.md](docs/phased-plan.md);
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) records the decision to implement that plan as a
single Laravel for Rust application with no PHP.

## Requirements

- Rust 1.99+ (`rustup`), Node.js 24 LTS, Git
- PostgreSQL 16+ (the framework's queue, session, and cache tables live there too)

## Getting started

```sh
cp .env.example .env            # then fill in APP_KEY, DATABASE_URL, TELEGRAM_BOT_TOKEN
npm ci
laravel migrate                 # or: cargo run -- migrate
npm run build
cargo run -- serve              # app on http://127.0.0.1:8000
cargo run -- queue:work         # queue worker (default + outbound queues)
```

## Operating bots

```sh
cargo run -- bots:register <token> --module referral --webhook-url https://your.host
cargo run -- bots:poll <slug>       # development long-poll loop instead of webhooks
cargo run -- bots:broadcast <slug> <text...>
```

`bots:register` validates the token against Telegram (`getMe`), stores it encrypted, generates
the per-bot webhook secret, and registers the webhook at
`POST /api/telegram/webhook/{slug}`.

`laravel dev` (with the [Laravel CLI](https://laravel.com/rust/docs/installation) installed)
runs the server, queue worker, and Vite dev server together.

## Testing

```sh
cargo test                      # unit + feature tests (isolated per-test database)
npm run types:check && npm run build
```

Feature tests use `#[laravel::test]` with `refresh_database`, so each test gets a rolled-back
copy of the schema. Outgoing Telegram HTTP calls are faked with `client::fake()` in tests;
end-to-end tests that hit the real Bot API run in CI with a stored secret.

## CI/CD and releases

- Every change goes through an issue, a pull request, and a green CI run before merge
  (squash merges only, Conventional Commit titles enforced).
- `master` runs the full pipeline: `cargo fmt`, `cargo clippy -D warnings`, `cargo test`
  (PostgreSQL service), frontend typecheck/lint/build, and the end-to-end suite.
- Releases are Git tags (`vMAJOR.MINOR.PATCH`, semantic versioning). Pushing a tag builds a
  release binary, frontend assets, and publishes a GitHub Release with notes.

## License

MIT. See [LICENSE.md](LICENSE.md).
