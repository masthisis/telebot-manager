# Architecture

## Decision record: full Rust, single application (2026-12-04)

The original phased plan (`docs/phased-plan.md`) specified a two-application monorepo: a pure
Rust platform plus a Laravel PHP / Filament admin panel talking to it over a signed HTTP API.
The owner has since directed that the product be **one full-Rust application with no PHP**,
built on **Laravel for Rust** (`laravel-rust` 0.1.x). This document records how the plan maps
onto that decision. Where the plan and this document disagree, this document wins.

## What the framework provides (and we use)

| Concern | Plan assumed | Actual implementation |
| --- | --- | --- |
| HTTP server | Axum directly | Laravel Rust router (`src/routes/`), `web` + `api` + `routes` groups |
| Admin panel | Laravel PHP + Filament | Inertia v3 + React + TypeScript + Tailwind pages (`resources/js/pages/`) served by the same binary |
| Panel → platform channel | Signed Admin API over HTTP | Direct in-process handlers, session-authenticated, policies for authorization |
| Queue | RabbitMQ topology | Laravel Rust database queue (`jobs`, `failed_jobs` tables); Redis optional later |
| Scheduler | cron + custom | `#[schedule::tasks]` in `src/console/mod.rs`, dispatching jobs |
| ORM | SQLx repositories | `#[model]` structs in `src/models/` with typed column queries, `create!`/`update!` |
| Migrations | SQL files | Rust migrations in `database/migrations/` (forward-only), compiled via `build.rs` |
| Outgoing HTTP | custom reqwest client | `laravel::http::client`, faked with `client::fake()` in tests |
| Telegram pipeline | dedicated Rust service | `telegram:poll` console command (long-poll) + webhook route; updates become jobs |
| Testing | cargo test + custom harness | `#[laravel::test]` feature tests, subsystem fakes (`queue::fake`, `client::fake`), live-Bot-API E2E in CI |

## Application layout

```
src/
  app.rs                 application configuration (migrations, auth, routing, middleware)
  main.rs                binary entry: serve, or run a console command
  testing.rs             test application factory (refresh_database, sync queue)
  routes/                web.rs (panel), api.rs (machine API), telegram.rs (webhook), channels.rs
  http/handlers/         resource-oriented handlers (bots, subscribers, broadcasts, ...)
  http/middleware/       HandleInertiaRequests, example middleware
  models/                Bot, Subscriber, Referral, SubscriptionPeriod, AnnouncementRule,
                         BroadcastJob, ContentItem, SupportTicket, SupportMessage, ActivityLog
  telegram/              Bot API gateway service + update types (src/telegram/)
  bot_modules/           per-family logic: referral, announcement, subscription, fanout,
                         content_feed, phone_support (actions + jobs)
  jobs/                  queued jobs (send_message, broadcast_batch, sweep_*, ...)
  console/               commands (telegram:poll, telegram:webhook-check) + the schedule
  services/              container services (TelegramGateway)
  events/  listeners/    decoupled side effects (SubscriberJoined, BroadcastFinished, ...)
database/
  migrations/            forward-only Rust migrations
  seeders/               default seeder (admin user)
resources/js/pages/      Inertia pages (Dashboard, Bots, Broadcasts, Subscriptions, ...)
tests/                   feature + unit + e2e tests (#[laravel::test])
```

## Runtime processes

One binary, three run modes (all plain console commands of the same app):

1. `serve` — HTTP server (admin panel + API + webhook endpoint).
2. `queue:work` — queue worker running bot jobs (sends, sweeps, broadcasts).
3. `telegram:poll` — long-poll `getUpdates` loop for bots without a webhook; dispatches
   `HandleUpdate` jobs.

## Data flow

```
Telegram (getUpdates / webhook)
  └─> HandleUpdate job
        └─> update router: bot slug -> module family
              └─> module actions (referral, subscription, ...)
                    ├─> models (PostgreSQL)
                    └─> queued SendTelegramMessage / broadcast jobs
                          └─> TelegramGateway (Bot API HTTP)  [faked in tests]
```

Admin panel and machine API read/write the same PostgreSQL database through the framework's
models; authorization for panel routes is session-based with policies, and the machine API
(`/api/v1/*`) accepts bearer tokens from `OPS_API_TOKEN`.

## Security notes

- Bot tokens are stored encrypted (`Encrypted<String>` columns) at rest.
- The webhook route validates Telegram's `X-Telegram-Bot-Api-Secret-Token` header.
- `OPS_API_TOKEN` gates the machine API; the panel is session + password (bcrypt via
  framework hashing), seeded admin account from `ADMIN_EMAIL` / `ADMIN_PASSWORD`.

## Testing strategy

- **Unit**: pure module logic (pricing rules, referral credit windows, batch splitting) —
  plain `#[test]` / `#[laravel::test]` without HTTP.
- **Feature**: HTTP tests through the router for panel pages and API endpoints, with
  `client::fake()` for Telegram and `queue::fake()` for side effects.
- **E2E**: boots the real binary against PostgreSQL + queue worker, exercises admin/API
  flows, and (when `TELEGRAM_BOT_TOKEN` is present, i.e. in CI) talks to the real Bot API:
  `getMe`, webhook hygiene, and a controlled send round-trip.
