# Bot Platform Rebuild — Full Phased Plan

**Stack:** Laravel Rust (pure-Rust runtime) + Filament 5 admin panel + Spatie packages (Rust & PHP)
**Infrastructure:** PostgreSQL · RabbitMQ · Redis · nginx (load balancing) · Docker Compose

| | |
|---|---|
| Document date | 2026-12-03 |
| Status | Draft for owner review — decisions with **[confirm]** tags need owner sign-off |
| Source | `telegram-bot-platform-rebuild-spec.md` (the "spec"). All aliases (B1–B10, Exchange X/Y/Z, Core Platform, P1/P2, networks A/B) are preserved; nothing here resolves them. |
| Audience | (1) The AI build agent that will implement the platform. (2) The owner, who reviews the decision record and runs/approves production operations. |
| Companion | Spec §0.4 hard rules apply throughout: no writes to any real database by the build agent, no secret values anywhere, production migrations/imports/deploys/webhook switches are run or approved by the owner, one at a time. |

---

## Contents

1. Executive summary and how to use this plan
2. Stack decision record
3. Target architecture
4. Data model (PostgreSQL)
5. Over-engineering verdicts (spec §4, M1–M16)
6. Answered owner questions (spec §10, Q1–Q20)
7. Bot module contracts
8. Spatie package map (Rust and PHP)
9. Messaging, queues and scheduler
10. Admin panel (Filament) and Admin API
11. Security and secrets
12. Testing and acceptance criteria
13. Deployment: Docker and nginx
14. Phase A — decisions, spikes, alias map
15. Phase 0 — foundations
16. Phase B — core platform
17. Phase C — B1 referral gate
18. Phase D — B2 and B3 announcement bots
19. Phase E — B4 subscription and B5 fan-out
20. Phase F — B6–B8 content feed
21. Phase G — B9–B10 phone support
22. Phase H — closeout, cutover runbook, rollback
23. Risks and mitigations
24. خلاصه فارسی (Persian summary)

---

## 1. Executive summary and how to use this plan

### 1.1 What this plan decides

The spec describes a rebuild of a 10-bot Telegram platform (referral gate, announcements, paid subscriptions, signal fan-out, content feeds, phone support) as abstract behaviour, data structures, legacy bugs to fix, acceptance criteria and a proposed phased migration. This document turns that spec into a concrete, buildable engineering plan on a specific stack, and — as instructed by the owner — **answers every open question** (spec §10, Q1–Q20) and **takes a verdict on every over-engineering mechanism** (spec §4, M1–M16), each with a recommendation. Items that materially change user-visible behaviour are tagged **[confirm]** and collected in §6.3; everything else is decided and implemented as written here.

### 1.2 The architecture in one paragraph

Two applications in one monorepo. **`apps/platform`** is the bot platform itself, created with `laravel new platform --rust`: the entire runtime — webhook ingress, update pipeline, typed Telegram client, six hand-written bot modules, queues, scheduler, durable broadcast workflows, exchange adapters, Core Platform integrations, imports — written in **Rust on Laravel Rust, with zero PHP code**, exactly as the owner instructed. **`apps/panel`** is a Laravel **PHP** application whose only job is the admin panel built on **Filament 5**: settings, reporting, members hub, payments, broadcasts. The two share one **PostgreSQL** database (panel reads directly with a read-only grant; mutations go through a signed internal Admin API exposed by the Rust platform), and one **RabbitMQ** message broker. **nginx** load-balances webhook traffic across platform replicas and fronts everything. Everything ships as **Docker Compose** services.

Why two apps: Filament (and the PHP Spatie packages) exist only in the PHP ecosystem; Laravel Rust cannot run them. The owner's "Max Rust" choice — *Rust owns the update pipeline, Telegram client and broadcasts; Laravel keeps only the admin panel, settings and reports* — maps exactly onto this split. The bot platform, the application the owner named, contains **no PHP at all**; the panel is the deliberate, explicit exception. Spatie ships both **Laravel-Rust crates** (27 crates at 0.1.0, published Dec 2026) and the well-known PHP packages, and this plan uses both halves where they actually run.

### 1.3 Beta-software warning (read first)

Laravel Rust was announced **2026-12-01** — two days before this document. It is in **beta**, "near feature parity" with Laravel PHP, and its first-party queue drivers are database, Redis, Amazon SQS and Laravel Cloud (no RabbitMQ). The Spatie Rust crates are **0.1.0** early releases ("try them in a side project first"). This plan therefore contains:

- A **Phase A spike gate**: four concrete verification spikes (multiple database connections, a RabbitMQ queue driver, timezone-aware scheduling, crate/API maturity) that must pass before Phase B commits the design.
- A documented **fallback for every spike** (§23) so a beta gap is a detour, not a dead end.
- Version pinning of `laravel-rust` (0.1.x) and every Spatie crate (0.1.0) in the lockfile.

The spec's own timing warning (legacy server expires "very soon", several weeks of work) still applies and is re-raised in §14 and §23.

### 1.4 How to use this plan

- Each build phase (§14–§21) cites the spec sections it implements (§2, §6.x, §11) so the builder agent can trace every requirement back to behaviour.
- §5 (M1–M16) and §6 (Q1–Q20) are the **decision record** the spec asks for; copy both into the new repository's README when Phase 0 creates it.
- Every phase ends with the spec §7 gates: tests green in containers, diff review, a manual run on a **staging bot token**, owner's go for cutover. One branch per phase; no commit, push or deploy without the owner's request.
- The **cutover runbook** (§22.2) is the standard procedure for every bot; per-phase sections only add bot-specific steps.
- No calendar estimates are included, per the owner's instruction; phases are sequenced by dependency and urgency (B1 first, per the spec).

---

## 2. Stack decision record

### 2.1 Decisions

| # | Decision | Choice | Why |
|---|---|---|---|
| S1 | Bot platform runtime | **Laravel Rust** (`laravel new platform --rust`), pure Rust, zero PHP | Owner instruction: use the official Rust flavor for this application with no PHP at all. Laravel Rust brings routing, typed validation, models, migrations (PostgreSQL first-class), queues, durable workflows, scheduler, Redis, encryption, testing with controllable clocks, and built-in OpenTelemetry — a direct match for the spec's needs. Axum + Tokio async core suits webhook + fan-out workloads. |
| S2 | Admin panel | **Filament 5** on a small **Laravel 13 (PHP 8.4)** app | Owner selection. Filament is the fastest way to build the spec's demanding admin surface (§2.10, §2.9.5, §6.3 panel pages): resource tables with filters/bulk actions, forms with repeaters for templates, relation managers, widgets. Filament is PHP-only, hence S3. |
| S3 | App topology | Monorepo, two apps: `apps/platform` (Rust) + `apps/panel` (PHP) | Resolves the "no PHP at all" instruction with the "Laravel keeps the panel" choice; clean write-side (Rust) / read-side + UI (PHP) split with one shared Postgres. |
| S4 | Database | **PostgreSQL 17** | Owner instruction (spec assumed MySQL-compatible; deviation noted, D-DEV-1). Laravel Rust generates Postgres SQL natively; JSONB for payloads/config, partial indexes, `numeric` for amounts. Core Platform stays MySQL-compatible — untouched, accessed via a limited second connection (spec D3). |
| S5 | Message broker | **RabbitMQ 4** (quorum queues, DLQ, management UI, `consistent_hash_exchange` plugin available) | Owner instruction. Carries: webhook update stream, platform job transport (via a custom queue driver, S6), panel→platform Admin API commands when async, progress events. |
| S6 | Queue driver for Laravel Rust | **Custom `laravel-rabbitmq` queue driver package** (in-repo, `lapin` AMQP client, packaged with `spatie/laravel-package-tools-rust`) | Laravel Rust has no RabbitMQ driver. A driver keeps the framework's job semantics (retries, middleware, chains, batches, workflows) on the owner's chosen broker. **Phase 0 spike** must prove the driver API is stable; fallback (Redis driver + explicit lapin consumer for the update stream) is documented in §9.4. |
| S7 | Cache / state / locks | **Redis 8** | Spec's "in-memory store": conversation state ("waiting for UID", B4 tx hash, OTP), rate-limit counters, distributed locks (one recheck per person), outbound per-bot token buckets, template/settings cache. Laravel Rust has built-in Redis support. |
| S8 | Web tier | **nginx** — load balancer + reverse proxy | Owner instruction. Terminates traffic from the existing TLS proxy (spec §1.2), load-balances platform replicas (`least_conn` + keepalive), serves panel via php-fpm upstream, serves feed media from the uploads volume, rate-limits webhook routes, upgrades WebSockets if Reverb is later enabled. |
| S9 | Deployment | **Docker + Docker Compose** (single host, multiple replicas) | Owner instruction. Multi-stage builds; the platform image is a compiled Rust binary + ffmpeg; compose profiles separate dev / import / prod. |
| S10 | Spatie packages | Rust crates inside the platform; PHP packages inside the panel | Owner instruction ("as much as needed in Rust"). Full map in §8. |
| S11 | Not used | Laravel Converse / Agent Kit, Nova, Octane | Converse (Dec 2026) connects AI agents to Telegram — wrong shape for deterministic, spec-exact bot flows with legacy callback formats. The spec demands exact behaviour parity, not conversational AI. |

### 2.2 Version pins (Phase 0 locks these in the lockfiles)

| Component | Version | Note |
|---|---|---|
| Rust toolchain | 1.99+ | Laravel Rust minimum |
| `laravel-rust` framework | 0.1.x (beta) | Pin exact; review changelog each phase |
| Node (panel assets, Vite) | 22.18+ or 24.11+ | Laravel Rust installer requirement; also used by the panel |
| Laravel PHP (panel) | 13.x | Current at plan time |
| Filament | 5.x | Current at plan time |
| PHP | 8.4-fpm | Panel runtime |
| PostgreSQL | 17 | Main database |
| Redis | 8 | Cache/state/locks |
| RabbitMQ | 4.x + `management`, `consistent_hash_exchange` plugins | Broker |
| nginx | 1.27+ | Edge |
| Spatie Rust crates | 0.1.0 each | Early releases; treat as vendored candidates |
| Spatie PHP packages | current stable each | Panel only |

### 2.3 Spec-constraint deviations (all owner-directed, all flagged)

| ID | Deviation from spec | Rationale | Risk |
|---|---|---|---|
| D-DEV-1 | Own database is **PostgreSQL**, not the existing MySQL-compatible server | Owner instruction; Laravel Rust first-class support | Low: all schema elements map; imports run from a scratch MySQL container into Postgres |
| D-DEV-2 | Stack is Laravel Rust instead of "another framework" the spec left open | Owner instruction | Medium: beta framework — §23 mitigations and spike gate |
| D-DEV-3 | RabbitMQ as broker instead of Redis/database queues | Owner instruction | Low/Medium: custom driver (S6) with fallback |
| D-DEV-4 | Panel is a separate PHP app instead of pages inside the bot application | Filament/Spatie are PHP-only; owner selected both Filament and "Rust owns the runtime" | Low: clean split, one database, signed Admin API |

Everything else follows the spec: containers on the existing host behind the existing TLS proxy, RTL admin UI in the organisation's language, background jobs with per-key rate limits and distributed locks, timezone-aware scheduler, audio converter in the runtime image.

---

## 3. Target architecture

### 3.1 Service map

```
                        ┌──────────────────────────── existing TLS proxy ───────────────────────────┐
                        │                            (unchanged, terminates TLS)                     │
Telegram ── webhooks ─▶ │  nginx :80/:443                                                            │
Core Platform ──────────┤   ├─ /webhook/{bot-uuid}      ▶ upstream platform (least_conn, keepalive)   │
Media consumers ────────▶│   ├─ /panel  (Filament)      ▶ upstream panel-php (php-fpm)               │
Uptime monitor ────────▶│   ├─ /healthz                ▶ platform (public, fixed text)               │
                        │   ├─ /uploads/… (media)      ▶ static, sendfile, immutable cache headers  │
                        │   └─ /up                     ▶ platform (framework health)                 │
                        └───────────────────────────────────────────────────────────────────────────┘
                                   │                          │                        │
                     ┌─────────────▼───────────┐  ┌──────────▼─────────┐  ┌──────────▼─────────┐
                     │ platform (Rust) ×N      │  │ panel-php (php-fpm)│  │ postgres :5432      │
                     │  webhook handlers       │  │  Filament 5 panel  │  │  platform schema   │
                     │  Admin API (signed)     │  │  reads read-only   │  │  panel schema       │
                     │  media/health routes    │  │  writes via API    │  │ core_platform grants│
                     └───────────┬─────────────┘  └──────────┬─────────┘  │ (second conn)      │
                                 │ publish                     │ Admin API │                    │
                     ┌───────────▼─────────────────────────────▼─────┐    └──────────┬─────────┘
                     │ rabbitmq :5672 / :15672                       │               │
                     │  tg.updates.*  platform.jobs.*  panel.events   │               │
                     └───────────┬────────────────────────────────────┘               │
                                 │ consume                                             │
                     ┌───────────▼────────────────┐   ┌───────────────┐   ┌────────────▼────────┐
                     │ platform-worker ×N (Rust)  │   │ redis :6379    │   │ Core Platform DB    │
                     │  queues, workflows, cron-   │   │ state, locks,  │   │ (MySQL-compatible,  │
                     │  like ticks, ffmpeg        │   │ rate limits     │   │  separate host)     │
                     └────────────────────────────┘   └───────────────┘   └─────────────────────┘
```

Supporting containers: `platform-scheduler` (single instance, timezone-aware task scheduling), `panel-queue` + `panel-scheduler` (backup, pruning, queue jobs), `scratch-mysql` (compose `import` profile only — restored legacy dumps for one-time imports).

### 3.2 Webhook → reply flow (hot path)

1. Telegram POSTs an update to `/webhook/{bot-uuid}` (nginx → one platform replica).
2. Handler: resolve bot by uuid → **constant-time compare** `X-Telegram-Bot-Api-Secret-Token` → refuse non-active bots (403). No database work beyond a cached bot lookup.
3. Insert into `telegram_updates` with unique `(bot_id, update_id)` — **idempotency on redelivery** (spec §5.2); duplicates ACK 200 and stop.
4. Publish a `ProcessUpdate` job to RabbitMQ (durable, publisher confirms) and return 200 immediately. Slow work never runs in the webhook request (spec §5.2).
5. A platform-worker consumes: upserts `bot_users` / `bot_chats`, captures **seen chats** (channel/group/supergroup chats mentioned anywhere in the payload), persists the inbound `messages` row, then routes to the bot module's `handle(update)` — private chats by default; group/channel updates **only if the module opts in** (B4 admin + signal groups); `callback_query` is passed with the **raw `callback_data` string** so every legacy format works (spec §2.3, §9).
6. Module replies go through the typed Telegram client; every outbound send writes a `messages` row (sent **or** failed — failures are stored, never thrown); 429/`retry_after` and 403-blocked are classified and retried/dropped per spec §2.4.

Ordering: updates are processed without strict ordering; all handlers are idempotent per `update_id` and per-state (spec §5.2 requires this anyway). If staging shows conversation-state races, enable the `consistent_hash_exchange` plugin and shard `tg.updates` on `(bot_id, chat_id)` (§9.3).

### 3.3 Panel → platform flow (commands and reads)

- **Reads:** Filament queries PostgreSQL directly through a **read-only grant** on platform tables (lists, filters, dashboards, exports) — fast, no API pagination, and "a bot's pages never read another bot's data" is enforced by query scopes + policies.
- **Writes:** every mutation (bot lifecycle, settings, templates, broadcasts compose/send, referral row/bulk actions, payment approve/reject, plans CRUD, imports, manual invites) goes through the platform's **Admin API** — HMAC-SHA256-signed (`timestamp + "." + body`, the same scheme the spec uses for the Core Platform client), restricted to the internal Docker network by nginx. Each Admin API action executes with the spec's guards, writes an `audit_logs` row, and returns an activity result the panel renders.

### 3.4 Monorepo layout

```
bot-platform/
├── apps/
│   ├── platform/                     # laravel new platform --rust  (zero PHP)
│   │   ├── src/
│   │   │   ├── app.rs                # Application::configure(): auth, routing, middleware, ticks
│   │   │   ├── routes/{web,api,channels}.rs
│   │   │   ├── http/handlers/        # webhook.rs, admin_api/*, health.rs
│   │   │   ├── models/               # one file per table (§4)
│   │   │   ├── modules/              # referral, announcement, subscription, fanout,
│   │   │   │                         # content_feed, phone_support (+ module.rs contract)
│   │   │   ├── telegram/             # typed client, update structs, callback data, keyboards,
│   │   │   │                         # HTML sanitiser, error classification
│   │   │   ├── jobs/                 # Queueable jobs (send recipient, recheck person, …)
│   │   │   ├── workflows/            # broadcast, import, media, referral run (durable)
│   │   │   ├── services/            # settings, templates/renderer, rate limits, locks,
│   │   │   │                         # audit, encryption, audiences, broadcast engine
│   │   │   ├── integrations/         # exchanges X/Y/Z, Core Platform DB + signed HTTP,
│   │   │   │                         # SMS verify, push P1/P2
│   │   │   └── console/              # import/export/ops commands
│   │   ├── database/{migrations,schema}/   # Rust migrations compiled into the binary
│   │   └── tests/                    # #[laravel::test] suites + fixtures
│   ├── panel/                        # Laravel 13 + Filament 5 (admin panel only)
│   │   ├── app/Filament/{Pages,Resources,Widgets}
│   │   ├── app/Support/AdminApi.php  # HMAC client
│   │   └── app/Support/PlatformScopes.php
│   └── packages/
│       └── laravel-rabbitmq/         # custom Laravel Rust queue driver (lapin), in-repo crate
├── deploy/
│   ├── platform.Dockerfile           # multi-stage cargo-chef build + ffmpeg
│   ├── panel.Dockerfile              # php-fpm + nginx pool
│   ├── nginx/nginx.conf              # load balancing, rate zones, media
│   ├── docker-compose.yml            # dev
│   └── docker-compose.prod.yml       # prod replicas + healthchecks
└── docs/                             # this plan (decision record copied to README), runbooks
```

---

## 4. Data model (PostgreSQL)

Base rules: every table `id bigserial`, `created_at`/`updated_at timestamptz` unless noted; FKs cascade from `bots`; all Telegram ids stored as `text` (chat ids) / `bigint` (user ids); money `numeric(24,8)`; JSON → `jsonb`; enums → `CHECK` constraints on `varchar` (easier to evolve than PG enum types). Secrets (bot tokens, webhook secrets, secret settings) are stored **encrypted** with the framework's crypt, key from environment.

### 4.1 Changes vs spec §3.1 (driven by §5 verdicts)

| Spec table | Verdict | Change |
|---|---|---|
| `admins` | keep | Lives in the **panel** schema; panel owns auth, roles via spatie/permission |
| `bots` | keep | `type` → `module` (enum of 6 modules); drop `library mirror FK` (M10); `metadata` → `config jsonb` validated per module (M5) + `webhook_error` column |
| `bot_users`, `bot_chats`, `messages` | keep | As spec (unique keys, indexes per §3.1); `payload jsonb` |
| `message_templates` + attachments | keep, reworked (M4) | Add `event_key` (unique per bot) — templates are addressed by event key (`start`, `uid_prompt`, …), seeded from module defaults, edited in place. Attachments ≤10 with `sort`, files on the private disk via spatie medialibrary-rust |
| `setting_definitions` | **drop** (M3) | Settings are typed Rust structs declared per module; no catalog table, no hash sync |
| `bot_settings` | keep, simplified (M3) | `bot_id + key + value` (+ `is_secret` implied by the module's schema; secrets encrypted; empty secret keeps old value) |
| `bot_features` | **drop** (M2) | Module declares its pages; no per-bot flags |
| `broadcast_drafts` + `broadcasts` | **merge** (M11, Q2) | One `broadcasts` table: `status` covers `draft→resolving→ready→sending→completed|partially_failed|failed|cancelled|expired`; keeps `audience_type`, `audience_filters jsonb`, `recipient_snapshot jsonb` (audience check before send), plus `source_chat_id`/`source_message_id` for Telegram-triggered broadcasts (B2/B3) |
| `broadcast_recipients` | keep | Unique `(broadcast_id, bot_user_id)`; statuses per spec; `telegram_message_ids jsonb` for album/delete |
| `audit_logs` | keep | Written by platform (runtime actions) **and** Admin API actions; panel displays; spatie activitylog writes the panel's own model changes |
| `referral_members`, `referral_uid_attempts`, `referral_runs` | keep | Per spec §3.1 including the soft-delete release/rebind semantics and the ownership rule (active or archived rows own a UID; soft-deleted non-archived rows are released and rebindable) |
| Framework tables | framework-provided | `jobs`, `failed_jobs`, `job_batches`, `cache`, `cache_locks`, `sessions` created by framework macros; the webhook library's mirror tables **not created** (M10); the unused conversation table **not created** (M14) |

### 4.2 New tables (spec §3.2, kept as specified)

`subscription_plans`, `subscribers`, `subscription_payments` (`tx_hash` unique), `channel_pool` (with `position` — legacy delete-button order), `relayed_messages` (unique `(source_chat_id, source_message_id, target_chat_id)`), `legacy_callbacks` (legacy `remove_all:` / `delete_` payload map), `admin_allowlist` (`bot_id`, `telegram_user_id`, `role`). B9/B10 OTP challenges live in Redis (hash, expiry, attempts) — no table.

### 4.3 Additions this plan makes

| Table | Purpose |
|---|---|
| `telegram_updates` | Idempotency + audit of every inbound update: `bot_id`, `update_id`, `kind`, `payload jsonb` (raw update), `processed_at`. Unique `(bot_id, update_id)` |
| `broadcast_receipts` | The campaign filter ("received broadcast N") as a first-class relation: `(broadcast_id, bot_user_id, delivered_at)`; index on `bot_user_id` |
| `import_runs` | One row per import execution: kind, source label, counts (created/updated/skipped/conflicts/rejected), report `jsonb` — supports "created + updated + skipped + conflicts + rejected = row count" verification |

### 4.4 External databases (spec §3.3, unchanged)

- **Core Platform production (MySQL-compatible)**: second connection, exactly the §3.3 grants (read customers/orders/order items/product children/agent pool/feed allow-lists/date function; write feed posts/tombstones/polls/answers, pending allow-list rows, Telegram-link + support columns after verification, agent load counter). All access through one `integrations/core_platform` module; parameterised queries by construction (`db::query!` binds — this is the fix for the legacy interpolation bug class).
- **Legacy bots DB**: never connected live; restored into the `scratch-mysql` compose-profile container; import commands read from it and write into Postgres; volumes for the ~6,400 referral members, ~3,200 B2 users, ~1,350 B3 users, ~19,800 B4 users + ~7,100 payments + 4 plans + pool of 8 + ~95,000 relay rows + ~10,000 delete-button payloads + ~1,500 B5 relay entries.
- **Legacy wallet DB**: out of scope (Q14).

---

## 5. Over-engineering verdicts (spec §4, M1–M16)

Each verdict follows the spec's guidance (delete indirection, keep behaviour). This table is the decision record the spec asks to keep in the project README.

| # | Mechanism | Verdict | What replaces it / why |
|---|---|---|---|
| M1 | Bot-type registry (folder scan) + scaffolder + feature-attacher | **Drop** | A fixed registry of 6 hand-written modules in one `modules/registry.rs`; each bot row names its module (enum). 10 bots → 6 modules with distinct logic; a second referral bot = copy the module, per owner preference (§0.2). |
| M2 | Per-bot feature flags | **Drop** | Modules declare their admin pages; no `bot_features` table, no sync on registration, no navigation filtering. All panel pages a module declares appear for its bots. |
| M3 | DB-backed setting catalog + hash sync + per-type ownership | **Drop → typed code settings** | Each module declares a typed settings struct (key, type, default, label, secret-flag) compiled into the binary; values in one `bot_settings(bot_id, key, value)` table. Secrets encrypted; empty secret keeps old value. No catalog duplication, no hash logic. |
| M4 | Template id stored in an integer setting per event | **Simplify → event keys** | Templates get an `event_key` unique per bot (`start`, `uid_prompt`, `uid_taken`, …), seeded with each module's defaults and edited in place. Removes ~20 pointer settings and the "0 = default" indirection while keeping templates fully admin-editable. |
| M5 | Per-type JSON config with legacy-key aliases | **Simplify → typed config structs** | One typed config struct per module validated at load (`config jsonb` on the bot). No aliases. Legacy-key mapping happens **once**, inside the importers (import-time migration), never at runtime. |
| M6 | Exchange adapter registry | **Keep** | `ExchangeAdapter` trait + registry of X/Y/Z; three real, different providers justify it (spec §2.9.3). Compile-time registry keyed by exchange enum. |
| M7 | Generic channel groups (`one_of`/`all`, labels, send_invite) | **Simplify → two named lists** | Referral config: `primary_channels: Vec<ChatId>` (one-of distribution) and `bonus_channel: Option<ChatId>` + `bonus_invite: bool`. Only these two groups exist (spec evidence). B4 keeps its own `channel_pool` table (positional, different semantics). |
| M8 | Audience strategies | **Keep as three functions** | `all_active`, `selected`, `core_platform` — in active use; implemented as an `Audience` enum, one resolver each. |
| M9 | Status transition tables | **Keep** | Bot, broadcast and run state machines guarded by transition checks; where possible Rust's type system makes illegal transitions unrepresentable. Catches bugs cheaply. |
| M10 | Third-party webhook library with mirror tables | **Drop** | Own webhook route per bot + raw Telegram JSON parsed into typed `Update` structs; `callback_data` stays a raw string for modules to parse (legacy formats). Kills mirror tables, the callback parser that blocks legacy buttons, and duplicate bot rows. |
| M11 | Draft → resolve → snapshot → send | **Keep, merged** | Audience check before send is used and useful (§2.10, §11). Merged into one `broadcasts` table with a `draft…expired` status set; the snapshot becomes the recipient source, inserted in chunks of 500. Q2 answer. |
| M12 | Referral person model + warn/grace/recovery/exemption/activity + runs | **Keep** (all rules implemented behind settings) | The person model and runs table are the audit backbone. Unused rules (activity, warn/grace, recovery, exemption) stay as **settings, default off for legacy parity** (Q3) — cost is configuration, not code paths in the hot path. Dropping them saves little and closes the "enforce later" door. |
| M13 | Six pipeline stage classes | **Simplify** | One update-pipeline function; steps as private functions in one module (cosmetic, per spec). |
| M14 | Unused AI-toolkit conversation table | **Drop** | Never created in Postgres. |
| M15 | Per-bot Core Platform API secret/base URL override | **Drop** | One environment-level config; one Core Platform exists. |
| M16 | Selected-users audience + direct message from users page | **Keep** | Used by referral bulk "message" and the users-page direct message. |

Net effect vs spec §3.1: `setting_definitions` and `bot_features` are never created; `broadcast_drafts` merges into `broadcasts`; no library mirror tables; settings and configs become typed Rust structures. Behaviour — what every bot does — is unchanged, per D1–D4.

---

## 6. Answered owner questions (spec §10, Q1–Q20)

As instructed, every question is answered with a recommendation, and the answer is implemented in the plan. Answers that the owner should still veto before implementation are tagged **[confirm]** and listed again in §6.3.

### 6.1 Answers

| # | Question | Answer (implemented) | Rationale |
|---|---|---|---|
| Q1 | One hand-written module per bot kind, dropping type machinery? Which §2.10 panel features are used? | **Yes** — 6 modules (referral, announcement, subscription, fanout, content_feed, phone_support); M1–M3, M5, M7, M10 dropped. All §2.10 panel pages are implemented (no evidence any is unused; safe default is to keep the surface the spec describes). | Matches owner preference §0.2; the only real users of "types" were two, and 10 bots map to 6 modules with distinct logic. |
| Q2 | Keep broadcast drafts with "check audience" before sending? (M11) | **Keep, merged** — one broadcasts table with draft/resolving/ready statuses; "check audience" writes the recipient snapshot, review, then send. | The review step protects against mis-targeted broadcasts (up to ~20k recipients); merging removes the second table and second state machine. |
| Q3 | B1 activity rules — keep as switches or drop? | **Keep as switches, default off** (parity with legacy: activity off, no warning, weekly recheck, recovery off). | D4 says legacy wins. Keeping the code as settings preserves the option to enforce later at zero behavioural cost; dropping it forecloses the option the spec explicitly wants observable. |
| Q4 | One panel login level, or per-admin per-bot permissions? | **Two roles** — `super_admin` (from environment, synced by command; only role that can remove admins and run imports) and `admin`, via spatie/laravel-permission. All admins see all bots; per-bot restriction is explicitly **not** built. | The spec's own panel is role-flat; per-bot-per-admin permissions add tables and UI the organisation has never asked for. Telegram-side admin power stays in the per-bot `admin_allowlist` (separate axis). |
| Q5 | Single-language bot and panel texts? | **Yes** — organisation's language only, right-to-left. All user-facing strings live in templates/language files seeded per module; panel locale set to the organisation's language with RTL direction. No i18n framework. | Matches spec §2.6 ("code contains no user-facing strings in the bots' language") and §2.10 (RTL panel). |
| Q6 | B1 welcome text states a different amount than the threshold — which is right? | **Show the configured minimum** via a `{{minimum}}` placeholder in the start template (default 190). **[confirm]** exact final wording/number with the owner during Phase C template seeding. | A template that quotes its own setting can never drift; the owner picks the number once, in one place. |
| Q7 | B1 observe vs enforce; does paid B4 credit protect from a B1 kick? | **Observe by default + manual bulk "kick low balance"** with live re-check per kick (exactly the legacy dashboard workflow). **Paid B4 credit protects: yes** — `paid_credit_protects = true` setting; a person with any active B4 subscriber credit > 0 is skipped by B1 kick actions (recommended: paid credit OR valid referral may stay). **[confirm]** before Phase C cutover. | Spec §6.1: the live legacy bot has not auto-kicked for months; enforcing on first run could remove many people. B4 credit protection is one indexed join in the same database and prevents paying customers from being kicked by the referral gate. |
| Q8 | Keep no UID rate limits (legacy) or enable them? | **Switch exists, default off** for parity; recommendation: enable the current-application limits (5 per 10 min, ≤10 distinct UIDs/day) after the first week of stable operation. | Off by default = zero behavioural drift at cutover (D4); the switch is cheap and rate limits already exist in the current application's semantics. |
| Q9 | B4 credit drops 1 per week (30-unit plan ≈ 30 weeks) — keep or daily? | **Keep weekly** (Saturday 06:06 in configured timezone) per D2 "copy its behaviour, exposed as settings". Setting `credit_mode = weekly \| daily` exists, default `weekly`. **[confirm]** — this is a business-model question. | D2 explicitly says copy the weekly cadence and expose it as a setting. |
| Q10 | Keep expiry reminders / gift / kick off? | **Keep off** — all three implemented behind settings, default disabled, per spec §6.3 ("exist in legacy but never run: build them behind settings, off"). | Spec instruction is explicit; settings preserve the option. |
| Q11 | Show a Rules step in B4? | **Yes — implement it**: Rules button shows a rules template (seeded with placeholder text the owner edits; legacy had no handler). **[confirm]** wording. | A button that does nothing is a support ticket generator; a template makes it owner-editable in the panel with zero code. |
| Q12 | Propagate edits in the signal relay? | **Setting `propagate_edits`, default off** (legacy does not propagate). Recommendation: turn on after cutover. **[confirm]**. | Parity at cutover; cheap to enable later (editMessageText per relayed copy). |
| Q13 | B5 still wanted? Protected copies like B4? | **Yes, build it** (Phase E with B4; registered **disabled** since dormant). Copies use `copyMessage` + `protect_content` like B4 (`align_with_b4 = true` default). **[confirm]** both points. | Owner decision D1 moves all 10 bots; B5 shares the relay engine built for B4 anyway. Protected copies match the organisation's clear direction on signal content. |
| Q14 | Legacy wallet gateway decision? | **Out of scope — not rebuilt, not decided here.** The legacy wallet DB, its encryption key and the private-key viewer stay decommissioned with the legacy server. Documented in §22 closeout so the decision is not lost. | Spec §6.3 "not rebuilt"; a separate decision by the owner (Q14 asks who decides — the owner does). |
| Q15 | Recreate the legacy media host and copy ~25 GB? Who controls DNS? | **Recreate: yes** — nginx serves `/uploads/…` from the media volume at the exact same public URLs. **Copy: only with owner approval** (Phase F step; rsync + checksums + spot URL checks). **DNS: owner-controlled** — the alias map holder points the media host; flagged as a Phase F precondition. | Core Platform pages embed these URLs; breaking them breaks the organisation's product. The copy is a one-time owner-approved operation (0.4). |
| Q16 | Keep the uptime health endpoint? | **Keep** — public `/healthz` returning the fixed "connected" text when the Core Platform database answers (implemented as a spatie/laravel-health-rust check; the external monitor keeps working unchanged). | Zero-risk compatibility with the external uptime monitor that watches the legacy endpoint today. |
| Q17 | Drop the "processing, please wait" message? | **Drop it.** The webhook ACKs immediately; the user's first feedback is the "sent ✅" reply with the remove button. | The waiting message existed to cover synchronous processing; the pipeline is async now. |
| Q18 | Texts for "phone not found" / "nothing purchased" (legacy silent)? Confirm B9's product. | **Write short, neutral texts** (tone matched to each bot's welcome template; seeded as editable templates with placeholder content) rather than silence. **B9's product id: set from the alias map at configuration time, not from the legacy value** — the spec flags it as probably copied from another bot. **[confirm]** texts and product ids during Phase G configuration. | Silence looks like a bug and generates support load; editable templates keep owner control of wording. |
| Q19 | Can the legacy server be extended during the migration? | **Ask to extend it** — treated as a hard dependency of the rollback plan (webhook switch-back) until Phase G completes. If it cannot be extended: legacy scripts must keep running elsewhere, or Phase C–G order must be re-planned with the owner. **[confirm] as the very first Phase A action.** | The spec's timing warning: the server expires "very soon", the work is weeks. Rollback (§22.2 step 6) requires the legacy receiver to exist. |
| Q20 | Who runs production migrations, imports, deploys and webhook switches? | **The owner**, one at a time, per 0.4. The build agent never touches production; every such operation ships as a documented runbook (make targets + compose profiles + Admin API calls) the owner executes and signs off. | Spec hard rule; unchanged. |

### 6.2 Implementation notes

- Q6, Q11, Q18 wording and Q7/Q13 toggles are all **template or setting values**, never code constants — the owner can adjust them in the panel post-cutover without a deploy.
- Q7's B4-credit protection is implemented as one SQL predicate joining `subscribers` on the person's chat id (`credit_units > 0 AND terms accepted`), evaluated before any kick executes — including inside manual bulk kick (live re-check first, per §6.1).

### 6.3 Confirmation checklist (owner signs before the matching phase)

| Item | Phase | Default if owner is silent |
|---|---|---|
| Legacy server extension (Q19) | A | Treated as available; escalated immediately if refused |
| B1 welcome amount wording (Q6) | C | `{{minimum}}` = 190 |
| Observe + manual kick, B4-credit protection (Q7) | C | observe; protection on |
| UID rate limits on/off at cutover (Q8) | C | off (parity) |
| Weekly credit cadence (Q9) | E | weekly |
| Rules button wording (Q11) | E | generic rules template |
| Edit propagation in relay (Q12) | E | off |
| B5 built dormant + protected copies (Q13) | E | yes / protected |
| Media host DNS + 25 GB copy approval (Q15) | F | host recreated; copy requires explicit approval |
| B9 product id + new reply texts (Q18) | G | alias-map value; neutral texts |

---

## 7. Bot module contracts

Every module is a hand-written unit implementing the same contract (spec §5.1): it declares which update kinds and chat types it accepts, its typed settings and config structs, its event templates with defaults, its admin pages (rendered by the Filament panel from the module's declaration), its scheduled jobs, and its `handle(update)` behaviour. Differences between bots served by one module are settings, never branches on bot names.

```rust
// modules/contract.rs — the shape every module implements
pub trait BotModule {
    fn key(&self) -> ModuleKey;                 // referral | announcement | subscription | fanout | content_feed | phone_support
    fn accepts(&self, ctx: &ChatContext) -> bool; // private always; group/supergroup/channel only if declared
    fn handle(&self, ctx: &ModuleContext, update: &Update) -> Result<()>;
    fn settings_schema(&self) -> SettingsSchema;  // typed keys, defaults, secret flags, labels (M3)
    fn config(&self, bot: &Bot) -> Result<SelfConfig>; // typed struct from bots.config jsonb (M5)
    fn templates(&self) -> Vec<TemplateSpec>;    // event_key, default body, buttons, attachments (M4)
    fn admin_pages(&self) -> Vec<AdminPageSpec>;  // rendered by the Filament panel
    fn jobs(&self) -> Vec<ScheduledJobSpec>;     // timezone-aware (scheduler)
}
```

### 7.1 Module: `referral` (B1) — spec §6.1

- **Accepts:** private chats only.
- **Config (typed):** minimum (190); exchanges X/Y/Z {enabled, label, referral link, per-exchange minimum}; exchange_selection auto/ask; primary_channels (one-of); bonus_channel + bonus_invite (off); admin_alert_chats; alerts.{new_member, uid_taken, invite_failed, recovered, exchange_error} (legacy parity: new_member + uid_taken + invite_failed on, recovered + exchange_error off); invite_mode single_use only (no join-request flow, spec §6.1.7); enforcement observe; kick_mode remove; no warning before kick; not-referred on recheck = failing; recheck everyone still in a channel; weekly recheck cadence with last_recheck_at seeded from import time; recovery off; activity rules off (implemented, switchable); uid rate limits off (switch); exchange Y balance fields.
- **Exchange checker:** fixed order X, Y, Z inside the checker; highest referral amount wins; ≥ minimum passes; precedence low > error > not_referral. Provider rules per spec §6.1.6 (Y: not-invited code or invite flag false = not referred; numeric-id retry for all-digit UIDs; amount = contract fee total + max(spot fee total, live spot balance only when still below minimum); X: user-list fallback when the asset endpoint does not decide; Z: non-digit UID = not referred; two "not found" codes; referral-verification fallback; legacy three-field rule). No automatic retries; provider status code read before treating non-2xx as transport failure; ≤5 calls/s per exchange; exchange-error admin alert throttled to 1/hour; secrets never appear in stored details.
- **Flow:** /start (legacy HTML welcome + `send_uid` inline button, raw callback data, no colon); unban-then-prompt; state "waiting for UID" never expires; /phone rules; typed-phone and shared-contact rules per spec §6.1.4–5 (non-national numbers accepted into metadata legacy_phone; digits + `+`, 6–20 chars); UID submission: `^[A-Za-z0-9]{3,32}` with retry (state kept), unban first, check all exchanges, **UID-taken check only after a passing check**, new/own-UID handling, invites (any primary → already member; else one one-use link to one random primary; bonus only if toggled), phone ask if missing; /status per spec §2.9.1.
- **Callback formats:** `send_uid` (legacy, colon-less).
- **Admin pages:** members directory (search UID/username/phone; filters: channel status, balance range, warned, phone present, campaign); row actions (recheck, live membership report, resend invites, kick optionally-notify, release UID, cancel warning, message); bulk actions (refresh channel snapshot ± balance with 429-resume and time budget, kick, release/restore, cancel warnings, request phone, message); header actions (scan stale, cancel scan, sync & enforce now, UID lookup rate-limited per admin, CSV export formula-guarded, CSV import queued with summary, users without UID); UID attempts page; runs page; settings page with seen-channel picker and identity resolver (public link → chat id; username → user who messaged the bot; private invite links refused).
- **Jobs:** weekly recheck dispatcher (per bot, interval + last_recheck_at, tracked runs, per-person Redis locks, 429 releases with retry_after, 6-hour run timeout), grace/recovery jobs (default off, switchable).
- **Templates:** start, uid_prompt, uid_invalid, uid_taken, not_referred, balance_low (quotes {{minimum}}), check_failed, pending, updated, already_member, invite, invite_failed, phone_request, phone_hint, phone_saved, not_your_number, invalid_phone, status, kicked_admin_html; admin alerts (new_member, updated, conflict, invite_failed, exchange_error, recovered); seeded defaults render without leftover placeholders, exchange placeholder lists enabled exchanges with links.

### 7.2 Module: `announcement` (B2, B3) — spec §6.2

- **Accepts:** private chats only.
- **Config:** phone_gate = none (B2) / typed_eligibility (B3) / contact_button (current messenger behaviour, available for future bots); B3: product id, per-chat eligibility attempt limit (anti-enumeration); feedback link (B2 welcome-back).
- **Flow:** B2 /start welcome-new/welcome-back, nothing else answered, `<` and `&` escaped in names inside HTML; B3 /start already-registered / typed mobile prompt; digit normalisation (ASCII digits kept, leading trunk 0 dropped, 10-digit national mobile; international prefix and native digits accepted as improvement), Core Platform lookup (customer with phone has a **paid** order containing the product) → register + success text, else "not found / not eligible"; registered users silent.
- **Telegram-admin flow (both):** admin = Telegram id in the bot's `admin_allowlist`. `/sendall <text>` broadcast HTML to all registered users; admin photo (optional caption) broadcast by file id; summary reply (sent/failed/skipped-as-already-sent + "reply /delete to remove"); reply `/delete` to own triggering message deletes every delivered copy within 48 h and replies "deleted N, failed M" / "nothing to delete"; idempotency keyed on `(admin_chat_id, admin_message_id)` — redeliveries never send twice, failed recipients not retried for the same source; other admin text ignored; video/document/voice from admins ignored; ≈600 msg/min per bot (per-bot outbound rate setting).
- **Callback formats:** none.
- **Admin pages:** users (with phone column, direct message action, import action), broadcasts list with progress/cancel/delete-from-Telegram, templates editor, settings.
- **Jobs:** broadcast send/delete recipient jobs; audience resolution; hourly draft expiry; 5-minute stuck-broadcast closer.

### 7.3 Module: `subscription` (B4) — spec §6.3

- **Accepts:** private + the approval group + the signal group (module opts into these two chats by id from config).
- **Config:** deposit addresses (networks A and B) + QR image assets; tutorial video (file id after first upload); support handle; half-price user; operator chat; approval group id; signal group id; channel pool table; credit cadence (weekly Saturday 06:06 in configured timezone; `credit_mode` weekly/daily); expiry reminders 7/3/1/0, expiry gift, expiry kick — all **off**; `propagate_edits` off; invite validity 2 days.
- **User flow:** /start template (prices from plans, steps, warnings, support handle; buttons Buy/Rules/Tutorial/Your credit); tutorial video by file id; credit status with membership date in local calendar + remaining units; Buy → active plans (one configured user half price); `product_buy:<id>` → two QR photos with addresses + wallet deep links + operator ping + cleanup memory; `buy_product_crypto:<asset>:<id>` → force-reply 64-char tx hash (state in Redis); hash reply → duplicate check → pending payment + "under review" + **approval card** with Approve/Reject/explorer link; non-reply text during the conversation must not crash.
- **Approval (fixed per D2):** buttons work only in the approval group and only for allow-listed admins; Approve = one transaction with row lock, require pending, set approved + approver, add credit **once**; then member-of-any-pool-channel check, least-used channel assignment, gift flag reset, unban across pool, one-use 2-day invite; Reject = reason menu `denys:{a,b,c}:<id>` → reason sent + **status set rejected**; approve-after-reject refused; admin card edited to show the outcome.
- **Signal relay:** every top-level message in the signal group `copyMessage`d with `protect_content` to all pool channels + delete button; replies copied as replies via `relayed_messages`; delete (admins only) removes all copies; legacy `remove_all:<id>` payloads imported with **channel order preserved**; edits not propagated (setting).
- **Admin command:** `/credit <username>` (admins only) — credit + assigned channel.
- **Admin pages:** payments (filters, approve/reject with the same guards), subscribers (edit credit, audited), plans CRUD, channel pool, manual invite link for a Telegram id (least-used channel, one-use, 1 day).
- **Jobs:** Saturday 06:06 credit decrement (single scheduler, lock, never below 0, exactly once per run); expiry reminders/gift/kick (off); relay copy/delete jobs.
- **Callback formats:** `product_buy:<id>`, `buy_product_crypto:<asset>:<id>`, `accept:<asset>:<id>`, `deny:<asset>:<id>`, `denys:{a,b,c}:<id>`, legacy `remove_all:<id>`.

### 7.4 Module: `fanout` (B5, dormant) — spec §6.4

- **Accepts:** private chat of the allowed sender.
- **Config:** allowed sender id; pool channels (B4 pool) + extra channel; `align_with_b4` = true (copyMessage + protect_content; legacy sent photo-by-file-id/HTML — ask, Q13).
- **Flow:** /start → "request sent"; others → "not allowed"; each sender message → copies to pool + extra channel; replies map; delete button `delete_<source_message_id>` removes copies and the notice; legacy relay-map file imported so old buttons work; no legacy signals-table insert, no photo download (broken in legacy).
- **Admin pages:** settings only. **Registered disabled** at cutover (dormant).
- **Callback formats:** `delete_<id>`.

### 7.5 Module: `content_feed` (B6, B7, B8) — spec §6.5

- **Accepts:** private chats only.
- **Config per bot:** feed category; allow-list table (Core Platform); support link; push driver P1/P2/none; P1 topic + title + service-account path; P2 app id/click URL/image; embed-code command on/off (B6, B8 on); dedup **on** (fixed legacy bug); media path scheme `uploads/<category>/<random hash>.<ext>` at legacy public URLs.
- **Flow:** sender checked against the allow-list (approved); unknown sender → pending row inserted **once** (fixed crash-on-repeat), profile photo stored where legacy did, "no access" reply with support-link button; allowed: text → post; photo (largest size) + caption → download → image post; video/animation/video note → video post; voice → download → convert MP3 (ffmpeg, queued) → voice post; document/audio → file post with original name; poll → poll row + answers (votes 0) + placeholder image post; embed command → force-reply → embed post; >20 MB → "file must be under 20 MB"; dedupe on (message id, category); insert into Core Platform feed table with **the same columns and value shapes the legacy code writes** (alias map; misspelled legacy column names kept); reply "✅ sent" with inline remove button `remove_<row id>`; push after insert (P1 topic or P2); `remove_<id>` → delete feed row + tombstone + "removed by <first last>"; media files stay on disk.
- **Admin pages:** pending allow-list entries viewer (Core Platform read), post log (read-only view of feed tables via the second connection), settings.
- **Jobs:** media download/convert/push jobs (queued; webhook ACKs at once); the "processing, please wait" message is dropped (Q17).
- **Callback formats:** `remove_<id>`.
- **Health:** public `/healthz` returns fixed "connected" text when the Core Platform database answers (Q16).

### 7.6 Module: `phone_support` (B9, B10) — spec §6.6

- **Accepts:** private chats only.
- **Config per bot:** product id (from alias map — B9's legacy value looks copied, not trusted, Q18); SMS provider key (secret) + verify template id; code length/expiry/attempts; per-phone and per-chat send rate limits; Telegram-link column family per bot; agent pool filter (B10: active agents only).
- **Flow:** /start → welcome (HTML); unrelated → welcome again; phone step: text contains digits and (a `phone_number` entity or text longer than 9 chars) → normalise exactly as the Core Platform stores phones → customer lookup → not found: neutral reply (legacy was silent; Q18) → linked to another Telegram id: "already active in another Telegram account"; send random numeric code via SMS template; store **only the code hash** (expiry + attempt limit); force-reply prompt; **no write to the customer row before verification** (fixed legacy bug); code step matches the reply to the **exact prompt message id** (fixed operator-precedence bug); wrong → "wrong code" + force-reply; right → write Telegram link columns of this bot's family, find paid orders of the bot's product, greet by name, assign least-loaded agent (increment counter; B10 filters active), one card per purchased product (product name + validity text + agent handle URL button); no purchase → neutral reply (Q18).
- **Legacy callbacks:** `"<user id>:<order id>"` → answer with support-validity text (30 days from support start, local calendar).
- **B9's success step:** implement B10's result step with B9's own welcome/menu texts (legacy calls a missing function — fixed).
- **Admin pages:** verification stats page (counts by outcome); settings.
- **Callback formats:** `"<user_id>:<order_id>"`.

---

## 8. Spatie package map (Rust and PHP)

Spatie published 27 Laravel-Rust crates (0.1.0, Dec 2026) plus framework-agnostic Rust tools; the PHP packages are unchanged. Both halves are used below — every entry has a concrete job. 0.1.0 crates are pinned and treated as vendored candidates (§23).

### 8.1 In the platform (Laravel Rust crates)

| Crate | Used for | Notes |
|---|---|---|
| `laravel-permission-rust` | Admin API caller roles? No — panel admins are PHP. Used for **platform-side role checks on Admin API scopes** if the driver needs per-scope roles; primarily kept for parity of the `admins` concept if the panel later moves into Rust. | Optional; may be dropped if Admin API scopes stay flat |
| `laravel-medialibrary-rust` | Template attachments (image/video/file, ordered), B4 QR images + tutorial video asset, feed-bots' sender profile photos | Feed media itself uses the custom media store (legacy exact paths/URLs — §7.5), not medialibrary, for URL compatibility |
| `laravel-activitylog-rust` | Platform audit logging to the spec's `audit_logs` semantics; Admin API + runtime actions (kick outcomes, release, rebind, recovery delivery failure, bot created, status changed, settings updated, broadcast started/completed, message sent) | Configure to the spec's table shape; if the crate's schema is fixed, wrap with a thin `Audit` service writing the same rows |
| `laravel-backup-rust` | Nightly Postgres dumps (via `db-dumper-rust`) to local/S3 target with cleanup and monitoring | Runs in `platform-scheduler`; media volume backed up separately (rsync job, owner-approved) |
| `laravel-health-rust` | Platform checks: Postgres, Redis, RabbitMQ, Core Platform DB (the `/healthz` "connected" check, Q16), disk space | Results surface in the panel health page |
| `laravel-schedule-monitor-rust` | Heartbeats for platform scheduled tasks (recheck dispatcher, Saturday credit, stuck-broadcast closer, draft expiry) | Panel page shows both platform + panel task heartbeats |
| `laravel-query-builder-rust` | Filter/sort/search standardisation on Admin API list endpoints (members, payments, users, messages, broadcasts) consumed by Filament tables | Keeps filter semantics in one place; the panel passes the same filter grammar it uses on direct reads |
| `laravel-tags-rust` | Broadcast campaign labels (the "received broadcast N" filter is a `broadcast_receipts` join; tags label campaigns for staff) | Optional |
| `laravel-package-tools-rust` | Packaging of the in-repo `laravel-rabbitmq` queue driver (S6) and any future internal packages | — |
| `simple-excel-rust` (framework-agnostic) | CSV **export** (formula-guarded: cells starting with `=`, `+`, `-`, `@` prefixed) and CSV **import** parsing (BOM strip, `NULL`/`\N`, any column order) | Used by import/export console commands and queued import jobs |
| `image-rust` / `image-optimizer-rust` | Feed photo processing (largest-size selection is by file id; any resizing the legacy media path requires, per alias map) | Only if legacy resizing URLs must keep working |
| `ray-rust` | Local debugging | Dev dependency only |
| `db-dumper-rust` | Postgres dump engine used by backup crate | Transitive |
| `laravel-webhook-client-rust` | **Not used** for Telegram (custom per-bot route + constant-time secret per M10/spec); candidate only if a future provider needs standard signature webhooks | — |
| `laravel-csp-rust`, `laravel-suspicious-login-rust`, `laravel-markdown-rust`, others | Not applicable to the platform (no HTML responses, no user login, no markdown rendering of user content) | Evaluated and rejected |

### 8.2 In the panel (Laravel PHP packages)

| Package | Used for |
|---|---|
| `spatie/laravel-permission` | Roles: `super_admin` (environment-synced) and `admin`; policies gate panel pages and the Admin API client |
| `spatie/laravel-medialibrary` | Panel-side assets only (logo, etc.); templates' attachments are managed by the platform via medialibrary-**rust** and displayed read-only |
| `spatie/laravel-activitylog` | Audit trail of panel-side model changes (admins, panel settings); displayed next to the platform `audit_logs` |
| `spatie/laravel-backup` | Panel DB schema backup + orchestration view of the platform's backups (backup-rust runs the dump; the panel page shows both) |
| `spatie/laravel-data` | Typed DTOs for Admin API requests/responses (bot status, broadcast progress, import summaries, referral action results) |
| `spatie/laravel-query-builder` | Panel-side JSON endpoints where Filament tables need server-side filter/sort (mirrors the platform's filter grammar) |
| `spatie/laravel-enum` | PHP enums for status/role vocabularies mirrored from the platform (native PHP enums used where Filament expects them; the package covers the rest) |
| `spatie/laravel-tags` | Optional: campaign labels mirrored from platform tags |
| `spatie/laravel-queue-monitor` | Panel queue dashboard: panel's own jobs + a custom page for platform `jobs`/`failed_jobs` tables and RabbitMQ management-API stats |
| `spatie/laravel-health` | Panel health page aggregating: panel checks + platform `/healthz` + broker/DB/disk probes |
| `spatie/laravel-schedule-monitor` | Panel scheduled tasks (backup, prune) heartbeats; shows platform heartbeats via the platform's schedule-monitor-rust data |

---

## 9. Messaging, queues and scheduler

### 9.1 RabbitMQ topology

| Exchange | Type | Bound queues | Purpose |
|---|---|---|---|
| `tg.updates` | direct (route by `bot.module`) | `updates.<module>` (durable, quorum) | Webhook ingress stream: one `ProcessUpdate` job per accepted update; per-module queues keep a slow module (e.g. media) from delaying others |
| `platform.jobs` | direct | `default`, `outbound.<bot_id>`, `imports`, `media` | Framework queue transport (custom driver, S6): `default` = recheck person, invites, referrals; `outbound.<bot_id>` = broadcast/relay sends, **one queue per bot** so per-bot rate limits are enforced by queue pace, not contention; `imports` = CSV/import long-runners; `media` = feed download/convert/push |
| `platform.events` | topic (`run.*`, `broadcast.*`, `bot.*`) | `panel.events` | Progress events (broadcast counters, run progress, bot health) for the panel's live pages (polled; Reverb optional later) |
| `panel.commands` | direct | `platform.commands` | Async Admin API commands when the panel does not need a synchronous answer (import kickoff, scan kickoff) |
| `dead-letter` (per queue) | — | `<queue>.dlq`, `<queue>.retry` | Non-retryable failures → DLQ (visible in RabbitMQ management UI + panel queue page); retryable failures → retry queue with per-attempt TTL delay (429 `retry_after`, backoff), redelivered to the origin queue |

Rules: every queue durable/quorum with delivery-mode persistent; publisher confirms on; consumers acknowledge after the handler returns; jobs are idempotent by design (spec §2.8, §5.2) so redeliveries are safe; DLQ depth alerts appear in the panel health page.

### 9.2 The custom RabbitMQ queue driver (S6)

An in-repo package `apps/packages/laravel-rabbitmq` built on `lapin`: implements Laravel Rust's queue driver interface so `#[derive(Queueable)]` jobs, chains, batches, job middleware, retries and workflows all run over RabbitMQ, publishing to `platform.jobs` with routing keys chosen by an `OnQueue`-style attribute (queue names: `default`, `outbound.<bot_id>`, `imports`, `media`, `updates.<module>`). **Phase 0 spike** proves the driver interface is stable enough on 0.1.x; the spike's exit test: dispatch, retry, delayed retry, batch progress and a workflow sleep/resume all pass against RabbitMQ in containers.

### 9.3 Redis usage (state, locks, rate limits)

- Conversation state (`referral:wait:<chat>`, `subscription:tx:<chat>` {plan}, `support:otp:<chat>` {code_hash, expires_at, attempts, prompt_message_id}) with TTLs per module (referral wait: **no expiry** per spec §6.1; OTP: minutes).
- Distributed locks (`lock:recheck:<bot>:<chat>`, `lock:broadcast:<id>`, `lock:credit_job`, `lock:scan:<bot>`) — one recheck per person at a time, one scheduler job instance per server-wide key; released with `retry_after` on Telegram 429 without advancing progress (spec §2.9.4).
- Rate limiters: inbound per-bot UID submission limits (switch, off by default), per-exchange 5 calls/s token buckets (retries count), outbound per-bot sends/minute (default 20; B2/B3 set to ≈600), SMS per-phone/per-chat, panel admin UID-lookup per admin, B3 eligibility per-chat anti-enumeration.
- Cache: bot config + settings + templates (invalidated on Admin API writes), seen-chat lists, exchange trade-stats cache (7-day per config).

### 9.4 Fallback if the driver spike fails

Webhook ingress keeps working regardless: the webhook handler publishes update envelopes to `tg.updates` via an explicit `lapin` publisher, and a console-command consumer (not the framework worker) runs the pipeline — this path does not depend on the custom driver at all. Framework jobs then run on the Redis driver; RabbitMQ remains the broker for the update stream, commands and events. Owner is informed of the deviation from S6 before Phase B proceeds (decision D-DEV-3 flagged).

### 9.5 Scheduler and ticks

- `platform-scheduler` (single container, singleton lock in Redis): **minute dispatcher** for referral runs (skip until interval passes; no overlap — tracked in `referral_runs`); **Saturday 06:06** B4 credit decrement in the configured timezone (one job, per-bot rows batched, never below 0, exactly once — guarded by a run lock and an `import_runs`-style ledger row); **hourly** draft expiry; **every 5 minutes** stuck-broadcast closer (recipients pending/sending 30+ minutes → failed, reason "stuck"); spatie backup-rust nightly; seen-chat prunes.
- Timezone support is a **Phase A spike**: verify task scheduling accepts a per-task timezone on 0.1.x. Fallback: compute the next UTC instant for the configured zone inside the command (a small tz-correct scheduling helper using `chrono-tz`), with a tick that re-checks.
- In-process ticks (`Application::configure().with_ticks`) are used only for cheap, single-process maintenance (metrics flush); never for cross-process scheduling, which the scheduler owns.

---

## 10. Admin panel (Filament) and Admin API

### 10.1 Panel structure (RTL, organisation's language)

- One Filament panel app, `fa`-style RTL locale (organisation's language set at configuration), theme per spec §2.10.
- **Global pages:** bots list (create with module picker, register/enable/disable/pause/health buttons → Admin API), admins (list; only `super_admin` removes admins; import actions visible to super admin only), global settings, health dashboard (platform + panel checks), queue dashboard (panel jobs, platform jobs/failed tables, RabbitMQ stats), schedule monitor (both apps' heartbeats), audit log (platform `audit_logs` + panel activity).
- **Per-bot (route-scoped) pages** (`/panel/bots/{bot}/…`, Filament tenant = bot; scoping enforced by global query scopes — never another bot's data):
  - **All modules:** dashboard (counts in one query), users (direct message action; referral UID column), chats, messages (delete one from Telegram), templates (event-keyed editor with buttons repeater and ≤10 ordered attachments), broadcasts (list, compose with audience check and variables check, progress with polling, cancel, delete from Telegram), settings (grouped by module schema; secret fields masked; empty secret keeps old value), profile (name/about/description/commands/menu; local save; push to Telegram on save; rate-limited push still saves locally).
  - **referral (B1):** members directory, UID attempts, runs, referral settings (primary/bonus channels with seen-channel picker + identity resolver), scan/import/export actions.
  - **subscription (B4):** payments, subscribers, plans, channel pool, manual invite action.
  - **content_feed (B6–B8):** allow-list pending entries, post log (read-only).
  - **phone_support (B9/B10):** verification stats.
- Filament's table filters/bulk actions map 1:1 to the spec's members-hub actions (§2.9.5): row actions (recheck, membership report, resend invites, kick with notify option, release UID, cancel warning, message), bulk actions (refresh ± balance, kick, release/restore, cancel warnings, request phone, message), header actions (scan stale, cancel scan, sync & enforce now, UID lookup, CSV export formula-guarded, CSV import queued, users without UID).

### 10.2 Admin API (the panel's write path)

- Signed request scheme (mirrors the spec's Core Platform client): `X-Panel-Timestamp` + HMAC-SHA256 of `timestamp + "." + body` with a shared secret from environment; 5-minute window; constant-time compare; bound to the Docker-internal network by nginx (no public route).
- Synchronous endpoints (Filament actions need answers): bot register/enable/disable/pause/health-check/profile-push, settings write, template write, broadcast check/send/cancel/delete, referral row actions (recheck, kick, release/restore, cancel warning, resend invites, message, membership report, UID lookup), payment approve/reject (same guards as the Telegram buttons), plans CRUD, channel pool edit, subscribers credit edit, manual invite link, users direct message, template preview render.
- Async endpoints (kick off jobs, poll status): imports (referral CSV, B2/B3 users, B4 set), scans, bulk refresh, bulk kick. Progress via `platform.events` → panel polling page.
- Every endpoint: writes an `audit_logs` row (acting admin from the panel session), returns a typed result DTO (`spatie/laravel-data` on the panel side).
- Admin API auth is service-to-service (the panel authenticates its admins via Filament login + spatie/permission roles; optional HTTP Basic in front of `/panel` per spec §2.11, health stays public).

### 10.3 Live progress

Broadcast/run/import progress pages poll (Filament `->poll()`), fed by `broadcasts` counters, `referral_runs.processed/total` and `import_runs` counts. If live updates become important, an optional later step enables the built-in Rust Reverb server + Laravel Echo on the panel — explicitly out of scope until the owner asks.

---

## 11. Security and secrets

| Surface | Control |
|---|---|
| Webhooks | Per-bot 32-char secret, constant-time compare (spec §2.3); inactive/paused bots refused 403; per-bot URL by bot uuid; nginx rate-limits `/webhook/` |
| Injection | Parameterised queries by construction (`db::query!` binds every capture; model/query builders compile to bound SQL) — the class of legacy string-interpolation bugs is unrepresentable |
| Secrets at rest | Bot tokens + webhook secrets + secret settings encrypted (framework crypt; key from env). Empty secret keeps old value |
| Panel | Email+password; optional HTTP Basic in front of panel + queue dashboard (health public); `super_admin` synced from environment by command; spatie/permission roles; per-bot tenant scoping |
| Admin API | HMAC-SHA256 timestamp+body, 5-minute window, internal-network only; audited |
| Telegram-side admin power | Per-bot `admin_allowlist` (Telegram user ids + role) — approve/reject, /sendall, /credit, signal relay delete, etc. checked against it; approval buttons only in the approval group (D2) |
| B4 money paths | Approval = one transaction + row lock + status guard (double-approve and approve-after-reject impossible); no public URL can change credit or kick (no such endpoints exist — legacy bug list) |
| OTP (B9/B10) | Codes stored hashed only; expiry + attempt limit; per-phone/per-chat send rate limits; **customer Telegram id written only after successful verification**; code reply matched to the exact prompt message id |
| Containers | Images contain no legacy folders or credentials (spec Phase B.9); secrets via environment files, never baked; media volume permissions; RabbitMQ/Redis/Postgres bound to the internal network, no published ports except through nginx |
| Logs | No secret values in code, prompts, documents, logs or commits (spec §0.4); Telegram token values redacted; provider messages never leak credentials into stored details (spec §2.9.3); raw updates are never written to web-readable files (legacy bug) |
| Legacy material | Never run indexing tools or external services over the legacy reference material (spec §0.4) |

Secrets inventory mapping (all values from the owner, per spec §8): bot tokens ×10 → encrypted bot rows; webhook secrets ×10 → encrypted bot rows; app encryption key + own DB creds → env; Core Platform DB creds (limited grants) → env; Core Platform HTTP API base URL/path/HMAC secret/timeouts/retries/chunk size → env; panel admin creds + optional HTTP Basic → env; exchange X/Y/Z credentials → encrypted secret settings; SMS key + template id → secret setting + setting; P1 service-account file → env path; P2 token/app id/URLs → secret + settings; deposit addresses + QR + tutorial video → settings + uploaded assets; channel/group ids, product ids, categories, support/feedback links → module config (settings); admin Telegram ids → `admin_allowlist`. Not migrated: legacy wallet encryption key, gateway wallet credentials, dead-bot tokens.

---

## 12. Testing and acceptance criteria

### 12.1 Test strategy

- **Platform (Rust):** `#[laravel::test]` isolated in-memory app + fakes + **controllable clock** — exactly what the recheck deadlines, Saturday-credit cadence, OTP expiry and broadcast stuck-closer need. Suites: `telegram` (client, sanitiser, error classification, keyboards), `pipeline` (upserts, seen chats, private-only, raw callbacks, idempotent redelivery), per-module suites (one file per module covering §6.x flows + every legacy callback format), `integrations` (exchange X/Y/Z **fixture servers** per provider shape and error code; signed Core Platform HTTP client with canned responses; SMS; P1/P2), `broadcast` engine, `referral` engine (person model, runs, locks), importers (against the scratch MySQL container with seeded legacy exports), `admin_api` (signature, guards, audit), plus a `docker-compose`-level smoke (nginx → platform → RabbitMQ → worker round trip).
- **Panel (PHP):** Pest tests — policies (super admin vs admin; per-bot scoping; 401 without HTTP Basic when configured; health public), Filament resources (filters, actions call Admin API client with faked responses), spatie packages wired (roles, media, activity).
- **Staging runs per phase:** every user-visible message and outcome exercised manually on a **staging bot token** (spec §7) — including the full §6.1 exchange outcome matrix (pass/low/not-referred/error per provider), B2/B3 admin broadcasts, B4 approval paths, feed posting against a disposable Core Platform-structure copy, B9/B10 SMS round trip.
- **Import checks (hard gate):** every importer verifies created + updated + skipped + conflicts + rejected = source row count, writes an `import_runs` report row, and is **idempotent** (second run = all skipped). Volumes from spec §3.4 become assertions in dry-run mode.

### 12.2 Acceptance criteria mapping (spec §11 → tests)

| Spec §11 group | Where covered |
|---|---|
| Platform (panel auth, bots lifecycle, scoping, catalog-free settings, seen chats, profile) | Panel Pest suite + platform `pipeline`/`admin_api` suites |
| Messenger and phone (/start, contact share, typed phone, normalisation, phone requests) | `announcement` module suite (contact_button gate mode = messenger behaviour) |
| Templates and broadcasts (variables, attachments, audience check, send, Core Platform signed client, legacy user import) | `broadcast` suite + `templates` suite + `integrations/core_platform` suite + importer suite |
| B1 config /start /status, ask mode, submission, exchange clients, checker, rechecks, members hub, CSV import, channel gateway, identity resolver, messages | `referral` suites + `integrations/exchanges` fixture suites + members-hub Admin API tests + importer tests — each criterion, including the **(changes)** items (one random primary channel; unban order; UID-taken after passing check; checker order/precedence; no warning, remove mode, observe default; not-referred fails on recheck; rate limits off), is an individual named test |
| New criteria (legacy callback formats per bot: `send_uid`, `accept:`, `deny:`, `denys:`, `product_buy:`, `buy_product_crypto:`, `remove_all:`, `delete_`, `remove_`, `"<user>:<order>"`; double-approve once; approval outside group refused; Saturday job decrements once; importers idempotent with matching counts; /sendall + photo + /delete with summaries; B3 eligibility; feed posts with legacy column shapes + tombstone; verified-before-write) | Each is a named test in the owning module suite; the callback-format tests are table-driven over raw `callback_data` strings |

The test suite is derived from spec §11; any criterion the owner later drops (§6 answers) removes the corresponding test by decision, not by omission.

---

## 13. Deployment: Docker and nginx

### 13.1 Images

- **`deploy/platform.Dockerfile`** — multi-stage: `cargo-chef` layer cache → build release binary (`laravel-rust` app + the `laravel-rabbitmq` driver crate) → runtime image: Debian slim + **ffmpeg** (voice→MP3; spec Phase A constraint "audio converter in the runtime image") + CA certs + the compiled binary (migrations are compiled in — no source shipped). No legacy folders, no credentials (spec §7 Phase B.9).
- **`deploy/panel.Dockerfile`** — PHP 8.4-fpm + extensions (pgsql, redis, bcmath, intl, amqp) + Nginx/php-fpm pool config + built Filament assets (Vite).
- **nginx** (stock image + mounted config): load balancer + reverse proxy + media server.

### 13.2 docker-compose services (prod profile)

| Service | Count | Notes |
|---|---|---|
| `nginx` | 1 | Edge; config below; healthchecks pass-through |
| `platform` | 2 (scale `--scale platform=N`) | Webhook + Admin API + health + media routes; `restart: unless-stopped`; healthcheck `/up` |
| `platform-worker` | 2+ | Queue workers (`default`, `outbound.*`, `updates.*`, `media`, `imports`); scale with load |
| `platform-scheduler` | **1** | Singleton (Redis lock); all cron-like jobs |
| `panel-php` | 1 | Filament app |
| `panel-queue` + `panel-scheduler` | 1 each | Panel jobs (RabbitMQ driver if Phase 0 spike passes for PHP too, else database driver) + backup/prune schedule |
| `postgres` | 1 | Volume + nightly `laravel-backup-rust` dumps; platform + panel schemas; `core_platform` **read/write grants only per spec §3.3 via the platform's second connection** |
| `redis` | 1 | AOF; internal only |
| `rabbitmq` | 1 | Management UI (:15672, internal); plugins: `management`, `consistent_hash_exchange` |
| `scratch-mysql` | (import profile only) | Restored legacy dumps; never connected from production |

Compose hardening: `healthcheck` on every service, `restart: unless-stopped`, internal network with only nginx publishing ports, `depends_on` with `condition: service_healthy`, `.env` files per service, no secrets in compose.

### 13.3 nginx — load-balancing configuration (highlights)

```nginx
upstream platform_upstream { least_conn; server platform:8080 max_fails=3 fail_timeout=10s; keepalive 64; }
upstream panel_upstream   { least_conn; server panel-php:9000; }

# webhook ingress: fast, small bodies, strict rate
location /webhook/ {
    limit_zone ... $binary_remote_addr 10r/s;       # rate zone defined in http{}
    client_max_body_size 64k;
    proxy_pass http://platform_upstream;
    proxy_http_version 1.1; proxy_set_header Connection "";
    proxy_connect_timeout 2s; proxy_read_timeout 10s; # Telegram retries on timeout
}
location /panel  { ... proxy_pass http://panel_upstream; }
location /uploads/ { internal-media; root /var/www/media; sendfile on;
    add_header Cache-Control "public, max-age=31536000, immutable"; }
location = /healthz { proxy_pass http://platform_upstream; }   # public, fixed text
location /up      { proxy_pass http://platform_upstream; }
```

Deployment story: the compiled binary + compose are the whole runtime (Laravel Rust ships migrations inside the binary; `laravel migrate` runs on deploy). The existing TLS proxy stays in front (spec §1.2) — nginx listens on the internal side; if the owner later retires that proxy, nginx terminates TLS directly (certs mounted, no config change to apps).

---

## 14. Phase A — decisions, spikes, alias map

**Goal:** every open decision closed; the beta stack proven on the four risky points; the alias map in hand; nothing production-facing touched. Spec §7 Phase A ("decide and ask, before any code").

1. **Owner session (one message, per spec §10):** present §5 (M1–M16) and §6 (Q1–Q20) of this plan as the decision record with recommendations; collect confirmations, especially the §6.3 checklist (legacy server extension first of all — Q19). Record answers in the repo README (decision log with date and owner note per item).
2. **Alias map handover:** receive the owner's private alias map (resolves B1–B10, Exchange X/Y/Z endpoints/field names/error codes, Core Platform table/column names incl. misspelled feed columns, P1/P2, SMS template ids, channel/group/admin ids, product ids). Store per §11 rules — no values in code or logs. Do not index the legacy reference material (§0.4).
3. **Spike 1 — multiple database connections:** Laravel Rust app with Postgres default + a MySQL-compatible second connection (Core Platform grants simulated in scratch containers) running reads/writes through one `integrations/core_platform` module. **Exit:** parallel queries + transactions on both connections pass tests. Fallback if failed: dedicated `core-platform-bridge` consumer or raw `sqlx` pool inside a service (the framework is built on sqlx) — decision D-ARCH-1.
4. **Spike 2 — RabbitMQ queue driver:** prove `#[derive(Queueable)]` dispatch, retry, delayed retry (429 `retry_after`), chains, batches and a workflow sleep/resume over the in-repo `laravel-rabbitmq` driver (§9.2). **Exit:** the §9.2 test list green. Fallback: §9.4 (explicit lapin ingress consumer + Redis driver).
5. **Spike 3 — timezone-aware scheduling:** prove per-task timezone scheduling of the Saturday 06:06 job in a configurable zone with DST transitions. **Exit:** job fires at 06:06 local across a DST boundary in the controllable-clock test. Fallback: §9.5 tz-computing command helper.
6. **Spike 4 — crate/API maturity:** pin `laravel-rust` 0.1.x + Spatie crates 0.1.0; run each intended crate (§8.1) in a scratch app for its exact use (medialibrary attachments, activitylog shape, health checks, backup dump/restore, query-builder filtering, simple-excel CSV round trip with formula guard). **Exit:** each use case works or is replaced by the fallback column in §8.1/§23 and the map is amended.
7. **Environment plan:** enumerate all §11 secrets with owners; agree who stores them (server env files, per service). Confirm the new server's outbound IP gets allow-listed on the three exchange partner portals **before** B1 cutover (Exchange Y rejects unknown IPs — spec §6.1 secrets note).
8. **Branch structure:** one branch per phase (spec §7); protected main; CI runs in containers only, never on the host.

**Phase A exit:** decision record signed; four spikes green (or fallbacks chosen and written into this plan's §23); alias map stored; legacy server extension confirmed (or escalated immediately).

---

## 15. Phase 0 — foundations

**Goal:** the monorepo, dev stack and CI standing, first webhook round trip.

1. Scaffold: `laravel new platform --rust` (apps/platform), `composer create-project laravel/laravel` + Filament 5 + the §8.2 Spatie packages (apps/panel), in-repo `laravel-rabbitmq` crate (apps/packages). Lock versions per §2.2. Copy §5 + §6 into the README as the standing decision record (spec §4 asks exactly this).
2. `deploy/docker-compose.yml` (dev): nginx, platform, platform-worker, platform-scheduler, panel-php, panel-queue, panel-scheduler, postgres (both schemas), redis, rabbitmq (management + consistent-hash plugins), `scratch-mysql` under the `import` profile. Healthchecks everywhere; one command brings the whole stack up (spec §7: tests run inside the project's containers, never on the host).
3. CI: fmt + clippy (deny warnings) + `#[laravel::test]` suite for platform; Pest + Pint for panel; `docker compose build` on every branch; a smoke job running the webhook→worker round trip against the compose stack.
4. Schema bootstrap: framework tables via macros (`jobs`, `failed_jobs`, `job_batches`, `cache`, `cache_locks`, `sessions`); §4 migrations drafted for every table with the spec's uniques/indexes; panel migrations (`admins`, spatie tables).
5. Env plumbing: `.env` schema for both apps; encrypted-secret bootstrap; super-admin sync command (panel); Admin API HMAC secret pair.
6. Skeletons: module registry with all six modules stubbed; template seed loader; first `#[laravel::test]` (health + webhook 403 paths).

**Phase 0 exit:** `docker compose up` → nginx → platform health green; CI green; both apps' skeletons boot; the decision record lives in the README.

---

## 16. Phase B — core platform

**Goal:** everything the spec lists under §7 Phase B, split between the Rust platform (runtime) and the Filament panel (UI). Behaviour per spec §2.

**Platform (Rust):**
1. Bot registry + lifecycle: register (getMe validation before any row, encrypted token + generated encrypted webhook secret, duplicate telegram id → validation error, status disabled, never touches the webhook), enable (setWebhook with secret_token + getWebhookInfo → active; command menu push failure ignored; failure → error + stored note), disable (remove only our own webhook), pause (403 while not active), health check, transition guards (M9).
2. Webhook ingress + update pipeline (§2.3, §5.2): per-bot route, constant-time secret, `telegram_updates` dedupe, seen-chats capture (chat, forward_from_chat, sender_chat, forward_origin.chat), private-only default with per-module group/channel opt-in, raw `callback_data`, full inbound record (text, caption, entities incl. `phone_number`, media kinds + file ids, poll, contact, reply_to_message id+text, forward origin, message id), idempotent redelivery.
3. Typed Telegram client (§2.4, §5.3): getMe/setWebhook/getWebhookInfo/deleteWebhook/setMyCommands/sendMessage/send stored media (single/album)/deleteMessage/getChatMember/createChatInviteLink (expiry + member limit)/banChatMember/unbanChatMember/typed `copyMessage` (with protect_content)/answerCallbackQuery/sendPoll/getFile + download (20 MB)/send by file id/persistent reply keyboards with placeholder/generic `invoke`; HTML sanitiser to Telegram's subset (headings → bold); oversized photo → document; caption on first attachment; every outbound send writes a `messages` row (sent or failed — never thrown); 429 + `retry_after`, 403-blocked classification; per-bot outbound rate limit (default 20/min).
4. Settings (M3) + templates (M4): typed module settings structs → `bot_settings`; event-keyed templates with ≤10 ordered attachments (medialibrary-rust) and buttons; renderer with `{{…}}` placeholders (unknown left untouched; variable check lists missing); secret settings encrypted, empty keeps old.
5. Broadcast engine (M11, §2.8): merged broadcasts table; audience check → snapshot (chunked insert of 500); ready → sending with per-recipient jobs on `outbound.<bot_id>`; idempotent per-recipient (no double send; unique status guard); 429 → pending + retry_after (min 30 s); 403 → blocked; counters under row lock → completed/partially_failed/failed; cancel; delete-from-Telegram **fixed** (match chat id + message id; update recipient status); Telegram-triggered broadcasts keyed on `(source_chat_id, source_message_id)`; zero recipients → complete at once; hourly draft expiry; 5-minute stuck closer (30+ minutes → failed "stuck").
6. Audience strategies (M8): all_active, selected, core_platform (signed HTTP client: timestamp header + HMAC-SHA256 of `timestamp + "." + body`; connection/5xx retries; phone chunks; risk levels/types as lists; base-URL never doubled).
7. Admin allow-list service (§3.2 table) + audit service (activitylog-rust → spec-shaped rows).
8. Admin API (§10.2): signed, internal; bot lifecycle, settings, templates, broadcasts, users direct message, template preview; health/status endpoints for the panel.
9. Core Platform second connection: exactly the §3.3 grants; one query module (read customers/orders/items/product children/agent pool/feed allow-lists/date function; write feed posts/tombstones/polls/answers, pending allow-list rows, link/support columns after verification, agent load counter). Pre-cutover check: verify the configured base URL answers from the new server; else switch to the alias map's alternative host (spec §7 Phase B.8).
10. First production deploy (owner-run): compose prod profile behind nginx behind the existing TLS proxy; image hygiene verified (no legacy folders/credentials; spec §7 Phase B.9).

**Panel (Filament):** login (+ optional HTTP Basic), super admin sync command, roles (spatie/permission), bot-scoped tenancy with global scopes, audit page, bots list + lifecycle actions, dashboards (counts in one query), users/chats/messages pages, templates editor, broadcasts compose/check/send/cancel/delete pages, settings pages (grouped per module schema; secret masking), profile editor (push to Telegram).

**Acceptance gates (tests, from spec §11):** panel 401s without Basic when configured; health public; registration stores a valid token disabled without touching the webhook; invalid token rejected before any row; disabling removes only our own webhook; no cross-bot reads; seen-channel criteria (channel post stores channel without user; promoted bot stores channel; removal does not; settings append keeps config); profile criteria (local save without calls; changes detected; rate-limited push still saves); broadcast criteria (variables filled before send; another bot's template refused; snapshot without local user creation; send refuses non-ready; repeated delivery never sends twice; audience strategies; signed client criteria).

**Phase B exit:** staging bot token end-to-end (register → enable → /start → template reply) + panel full walkthrough; deploy rehearsal on the server with the owner.

---

## 17. Phase C — B1 referral gate

**Goal:** spec §6.1 with parity settings (D4: legacy wins). Most urgent, highest traffic.

**Platform (Rust):** the `referral` module per §7.1 —
1. User flow: /start (legacy welcome HTML + `send_uid` raw button; clear state; **amount question** Q6 → template `{{minimum}}`); unban-then-prompt (unban only if banned); waiting state never expires; /phone, typed-phone, shared-contact rules with non-national numbers → `legacy_phone`; UID submission: normalise (native digits, invisible marks), `^[A-Za-z0-9]{3,32}` with state kept on invalid, rate-limit switch off, unban first, check all enabled exchanges in order X→Y→Z (highest amount wins; low > error > not_referral; messages), provider-specific rules per §7.1, UID-taken only after a passing check, new/own-UID handling, invites (any primary → already member; one random primary one-use link; bonus only if toggled), phone ask; /status with masked UIDs; callback answering (spinner fix).
2. Exchange adapters (M6): X, Y, Z with exactly the §2.9.3/§6.1 shapes; ≤5 calls/s per exchange (retries count); 429/401/unavailable classification; secrets never in stored details; missing credentials → no request; error alert throttle 1/hour.
3. Enforcement: observe by default; recheck everyone still in a channel weekly (last_recheck_at seeded from import); kick mode remove, no warning; not-referred on recheck = failing; recovery off; activity rules off (switchable); manual bulk "kick low balance" with live re-check per person and B4-credit protection (Q7); runs tracked in `referral_runs` with per-person locks and 429-release; members-hub actions (§7.1) exposed via Admin API; identity resolver (public link → chat id; username → user who messaged the bot; private invite links refused); CSV export formula-guarded; CSV import with §2.9.5 rules (BOM, `NULL`/`\N`, any column order, latest updated_at wins, is_wallet flag semantics, legacy created_at kept, missing bot users created, national mobiles → phone, others → legacy_phone, owner conflicts change nothing, reconciliation report).
4. Data import (owner-run, from scratch-mysql): export the legacy referral member table as quoted UTF-8 CSV in UTC (id, uid, username, chat_id, first_name, last_name, amount, exchange, is_wallet, phone, created_at, updated_at) → import → counts gate (created + updated + skipped + conflicts + rejected = row count) → report reviewed. Never seed default referral config over imported/hand-set config. History tables archived as dump only.

**Panel (Filament):** members directory with search/filters/actions (row, bulk, header), UID attempts, runs, referral settings page with seen-channel picker + identity resolver, campaign filter (via `broadcast_receipts`).

**Acceptance gates:** the full B1 block of spec §11 with the **(changes)** items as named tests; exchange fixture matrix (pass/low/not-referred/each error code per provider); importer idempotency + counts.

**Cutover (owner-run, §22.2):** add the new server IP to the three partner portals **before** switching; register B1 disabled with the real token; configure; import + count check; staging token run; stop the legacy B1 writer; delta-import; enable; verify `getWebhookInfo` (no last error, pending ≈ 0); real run; rollback = point the webhook back to the legacy URL (while the legacy server lives).

**Post-cutover:** ~1 week of observe-mode counts → owner decides on enforcement (Q7) and UID rate limits (Q8).

---

## 18. Phase D — B2 and B3 announcement bots

**Goal:** spec §6.2.

**Platform:** `announcement` module per §7.2 — phone_gate setting (`none` B2 / `typed_eligibility` B3 / `contact_button` = messenger behaviour for future bots); B2 welcome-new/back (feedback link from config; `<` and `&` escaped); B3 typed-mobile flow (ASCII digits, trunk 0 dropped, 10-digit national mobile, international prefix + native digits accepted as improvement; Core Platform paid-order + product eligibility lookup; per-chat attempt limit); Telegram-admin flow: `/sendall`, photo broadcast by file id, summary reply, reply `/delete` with 48-h deletion, idempotency on (admin chat id, admin message id), other admin inputs ignored; ≈600 msg/min rate setting; **connect to the Core Platform DB only when needed; degrade gracefully** (legacy B3 died when it was down — fix per §9).

**Imports (owner-run):** B2 users (prefer newer UTF-8 name columns; check old single-byte columns for non-ASCII first; never dump single-byte), B3 users (phones already 10-digit — every user has a phone after import); source label parameterised; broadcasts logs not imported; legacy rows never rewritten.

**Panel:** users pages (phone column, direct message, import), broadcasts list, templates, settings (incl. phone_gate, product id, attempt limits).

**Acceptance gates:** messenger/phone block + templates/broadcasts block of §11 (contact-button semantics covered via the module's gate mode); new criteria: `/sendall`, photo broadcast, `/delete` with summaries; B3 eligibility (product setting, paid status) tested against a disposable copy of the Core Platform tables.

**Cutover:** per-bot, B2 then B3 (§22.2), delta-imports between stop and enable.

---

## 19. Phase E — B4 subscription and B5 fan-out

**Goal:** spec §6.3 + §6.4.

**Platform — `subscription` (B4):** the buy flow (plans, half-price user, QR photos + addresses + deep links, operator ping, cleanup memory), tx-hash force-reply conversation (Redis state; non-reply text must not crash; handle channel posts and every update kind — legacy crash fixes), duplicate-hash warning, pending payment + approval card with Approve/Reject/explorer link; **approval fixes (D2):** group-id check + `admin_allowlist` check + one transaction with row lock + pending-status guard → credit added exactly once; reject reason menu `denys:{a,b,c}:<id>` → reason sent + **status set rejected**; approve-after-reject refused; card edited with the outcome; least-used pool channel + gift reset + unban across pool + one-use 2-day invite; "already a member, time extended"; `/credit <username>` admins only; Saturday 06:06 TZ credit job (ledger-guarded, single run, never below 0; **weekly per D2**, daily mode exists); expiry reminders/gift/kick implemented off; signal relay: `copyMessage` + protect_content, replies mapped via `relayed_messages`, delete removes all copies (admins only), edits not propagated (setting Q12); Rules button implemented (Q11).

**Platform — `fanout` (B5):** per §7.4, aligned with B4 copies (`align_with_b4` default on, Q13); registered **disabled** (dormant).

**Imports (owner-run, scratch restore):** plans (4); users with credit/terms/gift/assigned channel (~19,800); payments (~7,100; legacy status text 1/2/3 → enum; user/plan text ids resolved; tx_hash unique); channel pool (8, **position order kept**); relay map (~95,000; reply rows with the broken group id: skip and count, or repair — default skip, reported); delete-button payloads (~10,000) → `legacy_callbacks` so `remove_all:<id>` works; open tx conversations. Idempotent; counts gate; no legacy signals table, no legacy panel tables.

**Panel:** payments (filters, approve/reject with the same guards), subscribers (credit edit, audited), plans CRUD, channel pool, manual invite link action, relay map viewer.

**Acceptance gates:** new criteria — double-approve credits once; approval outside the group refused; reject sets rejected; Saturday job decrements once per run; legacy `remove_all:` and `delete_` buttons work after import; every B4/B5 callback format table-driven; importer idempotency + counts.

**Cutover:** B4 per §22.2 with the extra step — **stop the legacy cron jobs at the same moment** (scheduled jobs must run on exactly one server); B5 stays disabled (dormant, owner's call to enable).

---

## 20. Phase F — B6–B8 content feed

**Goal:** spec §6.5.

**Platform — `content_feed`:** per-bot settings (category, allow-list table, support link, push driver, embed command, dedup on); unknown sender → pending allow-list row inserted **once** + profile photo stored + "no access" reply with support button; allowed sender flows: text / photo+caption (largest size) / video / animation / video note / voice → MP3 (ffmpeg, queued) / document / audio / poll (poll + answers votes 0 + placeholder image) / embed-code force-reply; >20 MB message; dedupe (message id, category); Core Platform feed insert with **legacy columns and value shapes exactly** (alias map, misspelled names kept); "✅ sent" reply with `remove_<row id>` button; push (P1 topic / P2) after insert; `remove_<id>` → feed row delete + tombstone + "removed by …"; media stored at `uploads/<category>/<random hash>.<ext>` behind nginx at the **same public URLs** (legacy media host recreation, Q15); download/convert/push queued — webhook ACKs at once; "processing, please wait" dropped (Q17); public `/healthz` returning the fixed "connected" text when the Core Platform DB answers (Q16).

**Infrastructure (owner actions):** media disk/volume + nginx route on the new server; DNS cutover for the legacy media host (owner-controlled); **optional, owner-approved:** copy ~25 GB existing media (rsync + checksums + spot URL checks) — a separate step the owner approves (Q15).

**Panel:** pending allow-list viewer, post log (read-only Core Platform view), settings.

**Acceptance gates:** feed posts written with the legacy column shapes against a **disposable copy of the Core Platform feed tables' structure**; tombstone on remove; dedupe always on; unknown-sender repeat insert does not crash; 20 MB boundary; queued pipeline ACKs immediately; health endpoint text.

**Cutover:** per bot (B6, B7, B8 one at a time, §22.2) — DNS + media copy must precede each bot whose historical media the Core Platform pages embed.

---

## 21. Phase G — B9–B10 phone support

**Goal:** spec §6.6.

**Platform — `phone_support`:** welcome HTML; unrelated → welcome again; phone step (digits + (`phone_number` entity or text > 9 chars); normalisation consistent with Core Platform storage); customer lookup; "already active in another Telegram account" on cross-link; not-found → neutral reply (Q18); SMS verify-template send; **code hash only** (expiry, attempt limit); per-phone + per-chat send rate limits; force-reply prompt; **no Telegram-id write before verification**; code step matched to the **exact prompt message id** (operator-precedence fix); wrong code → "wrong code" + force-reply; right → write this bot's link columns, paid orders of the bot's product (id from the alias map, Q18), greet by name, least-loaded agent assignment (B10: active only; counter increment), product cards with validity text + agent handle button; no purchase → neutral reply; legacy `"<user id>:<order id>"` callbacks answered with the validity text; B9's success step implemented with B10's result step and B9's own texts (missing-function fix).

**Panel:** verification stats, settings (product id, SMS template, limits).

**Acceptance gates:** OTP criteria (hash, expiry, attempts, rate limits, verified-before-write, prompt-id match); assignment least-loaded + active filter; legacy callback answer; parameterised queries everywhere (by construction).

**Cutover:** per bot (B9, B10), §22.2, against the real SMS provider at staging first, then live.

---

## 22. Phase H — closeout, cutover runbook, rollback

### 22.1 Closeout tasks

1. **Rotate every bot token and key** (several leaked into legacy logs — spec §7 cutover step 7): 10 bot tokens, webhook secrets regenerated, Admin API HMAC pair, exchange credentials if ever exposed, SMS key. Re-register webhooks after rotation; verify each bot's `getWebhookInfo`.
2. **Legacy decommission checklist:** media copy verified (URL spot checks from Core Platform pages) → DNS TTL expired → legacy scripts stopped → legacy DB dumped and archived (spec: history tables archived as dumps) → server release only after the owner confirms no rollback is needed.
3. **B1 enforcement review:** observe-mode counts presented → owner decides enforce vs manual-kick-only (Q7); enforcement switch is a setting, not a deploy.
4. **Monitoring handover:** spatie health pages + schedule monitor + RabbitMQ DLQ alerts + backup verification restore rehearsal; OpenTelemetry traces flowing to the chosen backend.
5. Runbooks consolidated in `docs/`: cutover, rollback, imports, backup/restore, credential rotation, "add a bot" (register a new bot on an existing module), "add a second referral bot" (copy the module under a new name, per §0.2).

### 22.2 Standard cutover runbook (every bot)

| Step | Action | Actor |
|---|---|---|
| 1 | Deploy current images; register the bot **disabled** with its real token (getMe-validated) | Owner |
| 2 | Configure settings, templates (texts copied **literally** from the legacy reference package per spec §6 preamble), ids, admin allow-list | Owner + agent |
| 3 | Import the bot's data; verify counts (created + updated + skipped + conflicts + rejected = source rows); read the report | Owner runs, agent verifies |
| 4 | Manual run on a **staging token** against the same module; checklist per phase (§§16–21 acceptance gates) | Agent, owner reviews |
| 5 | Stop the legacy writer/cron for this bot; delta-import rows created since the first import | Owner |
| 6 | Enable (moves the webhook); check `getWebhookInfo` (no last error, pending ≈ 0); one real transaction per critical flow | Owner |
| 7 | Rollback (available while the legacy server lives): point the webhook back to the legacy URL; the new system refuses updates for a non-active bot and keeps its data | Owner |

### 22.3 Rollback notes

- Webhook switch-back is the primary rollback for every bot; data written by the new system during a rolled-back window is preserved (soft-delete semantics; imports idempotent).
- The media host (Phase F) has no instant rollback: DNS points back to the legacy server only while it lives; hence media copy verification precedes DNS cutover.
- After Phase H rotation, webhook rollback to legacy is no longer possible (rotated tokens) — the owner decides when the "legacy rollback window" closes.

---

## 23. Risks and mitigations

| # | Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|---|
| R1 | Laravel Rust is **beta** (released 2026-12-01), "near feature parity" | Medium | High | Phase A spikes gate the four risky areas; exact version pins; changelog review each phase; fallbacks documented (multi-DB via sqlx service, scheduler via tz-computing command, queue driver via §9.4). Escalation: if a framework blocker appears mid-phase, owner decides between waiting for the fix (weeks per Laravel's stated gap-closing pace) or the emergency fallback — porting the blocked module's *panel-visible* bits only; the runtime stays Rust. |
| R2 | Custom RabbitMQ queue driver maintenance burden | Medium | Medium | Driver scope kept minimal (dispatch/retry/delay/batch semantics only); fallback path (§9.4) coexists and is tested in CI; driver is a small in-repo crate, fixable without upstream |
| R3 | Spatie Rust crates at 0.1.0 | Medium | Medium | Each crate has a §8.1 fallback (thin internal service or PHP-side equivalent); crates used where failure is recoverable (backup, health, schedule monitoring) and avoided in the money paths (B4 approval logic is hand-written, audited code) |
| R4 | Legacy server expires before Phase G (spec timing warning) | Medium | High | Q19 first action of Phase A: extend the server or relocate legacy scripts; rollback window depends on it; phase order is fixed by urgency (B1 → … → B9/B10) |
| R5 | Exchange providers reject the new server IP / change responses | Low | High | IP allow-listing **before** B1 cutover (Phase A step 7); fixture-based tests from the alias map's documented shapes; error classification never assumes 2xx (spec §6.1 provider rules) |
| R6 | B4 approval race / double credit | Low | High | Single transaction + row lock + status guard; approve-after-reject refused; named tests; audit row per decision |
| R7 | Media URL breakage breaks Core Platform pages | Low | High | Same-URL recreation behind nginx; 25 GB copy owner-approved with checksums + URL spot checks before DNS |
| R8 | Leaked legacy secrets exploited post-migration | Medium | Medium | Phase H rotation of every token/key; no secrets in code/logs at any point (§11) |
| R9 | Import mismatches (charset, counts) | Medium | Medium | Quoted UTF-8 CSV in UTC; single-byte column checks before B2 dump; hard counts gate; idempotent second runs; reconciliation reports reviewed before webhook switch |
| R10 | Ordering/races in async update processing | Low | Medium | Idempotent handlers (update_id dedupe + state idempotency); consistent-hash sharding option (§3.2); staging load test at ~600 msg/min broadcast rate |
| R11 | Single-host scale ceiling | Low | Low | Compose replicas scale on one host; nginx already load-balances; the architecture (broker + stateless platform + workers) moves to multiple hosts unchanged if ever needed |

---

## 24. خلاصه فارسی (Persian summary)

این بخش، خلاصه‌ای راست‌به‌چپ از کل سند برنامه است: پشته فناوری، معماری، تصمیم‌ها، فازها، موارد نیازمند تأیید مالک و ریسک‌ها. متن اصلی و معیار دقیق، نسخه انگلیسی همین سند است.

### ۲۴.۱ پشته فناوری و معماری

- **اپلیکیشن پلتفرم (`apps/platform`)**: با دستور رسمی `laravel new platform --rust` ساخته می‌شود؛ تمام زمان اجرا — دریافت وبهوک تلگرام، خط لوله پردازش آپدیت‌ها، کلاینت تایپ‌شده تلگرام، شش ماژول دست‌نویس ربات‌ها، صف‌ها، زمان‌بند، موتور پیام‌های گروهی (broadcast)، آداپتورهای سه صرافی، اتصال مستقیم و محدود به دیتابیس Core Platform و ایمپورت داده‌های قدیمی — **کاملاً با Rust و روی فریم‌ورک Laravel Rust و بدون حتی یک خط PHP** نوشته می‌شود.
- **پنل مدیریت (`apps/panel`)**: یک اپ کوچک Laravel PHP به همراه **Filament 5**؛ چون Filament فقط در اکوسیستم PHP وجود دارد و انتخاب مالک همین بود. پنل فقط مسئول رابط کاربری مدیریت، تنظیمات و گزارش‌هاست.
- **جداسازی خواندن/نوشتن**: پنل دیتابیس PostgreSQL را با دسترسی فقط-خواندنی می‌خواند (فهرست‌ها، فیلترها، داشبوردها) و هر تغییری را از طریق یک **Admin API امضاشده (HMAC-SHA256)** به پلتفرم Rust می‌فرستد؛ اجرای واقعی و ثبت audit در سمت Rust انجام می‌شود.
- **زیرساخت**: PostgreSQL 17 (دیتابیس اصلی)، RabbitMQ 4 (پیام‌ساز: جریان آپدیت‌ها، صف کارها، رویدادهای پیشرفت) با درایور صف سفارشی RabbitMQ برای Laravel Rust، Redis (وضعیت گفتگو، قفل‌ها، محدودیت نرخ)، nginx (توزیع بار بین نمونه‌های پلتفرم، سرو پنل، سرو فایل‌های رسانه در همان URLهای قدیمی)، و همه‌چیز با **Docker و Docker Compose** روی همان سرور پشت همان پروکسی TLS فعلی.
- **بسته‌های Spatie**: در سمت Rust از کرِیت‌های رسمی ۰.۱.۰ اسپتی استفاده می‌شود (medialibrary برای پیوست‌ها، activitylog برای audit، health، backup، schedule-monitor، query-builder، simple-excel برای CSV، package-tools برای بسته درایور RabbitMQ و…) و در سمت PHP پنل (permission، data، activitylog، backup، queue-monitor، health و…). همه در نقشه دقیق بند ۸ همین سند مشخص شده‌اند.

### ۲۴.۲ تصمیم‌های کلیدی نسبت به سند مشخصات

- از ۱۶ مکانیسم «بیش‌مهندسی‌شده» سند (M1 تا M16): **حذف** رجیستری تایپ‌ها، فلگ‌های فیچر، کاتالوگ تنظیمات در دیتابیس، جدول‌های کتابخانه وبهوک و کانفیگ‌های عمومی کانال (M1، M2، M3، M5، M7، M10، M14، M15)؛ **ساده‌سازی** الگوی قالب‌ها به «کلید رویداد» و ادغام جدول draft در جدول broadcast (M4، M11، M13)؛ و **حفظ** رفتارهایی مثل مدل person و runs، آداپتورهای صرافی، استراتژی‌های مخاطب و جدول گذار وضعیت‌ها (M6، M8، M9، M12، M16).
- هر ۲۰ پرسش باز سند (بخش ۱۰) پاسخ داده شده و در سند اصلی (بند ۶) با دلیل و نحوه پیاده‌سازی آمده است؛ از جمله: حالت **observe** به‌علاوه کیک دستی برای B1 (با محافظت اعتبار خریداری‌شده B4)، حففت کادنس هفتگی اعتبار (شنبه‌ها ۰۶:۰۶ با منطقه زمانی قابل‌تنظیم)، رها کردن سوییچ‌های قوانین فعالیت (خاموش برای هم‌ارزی با نسخه قدیمی)، ساختن B5 در حالت غیرفعال، حفظ endpoint سلامت عمومی، بازسازی هاست رسانه با همان URLها، و حذف پیام «processing, please wait».
- انحراف‌های مجاز از سند مشخصات به‌خواست مالک ثبت شده: PostgreSQL به‌جای MySQL برای دیتابیس خودِ سیستم، RabbitMQ به‌عنوان پیام‌ساز، و تفکیک پنل PHP از پلتفرم Rust.

### ۲۴.۳ فازها (بدون برآورد زمانی، به‌خواست مالک)

| فاز | محتوا | نتیجه |
|---|---|---|
| A | تصمیم‌ها، چهار اسپایک بتا (اتصال چند‌دیتابیسی، درایور RabbitMQ، زمان‌بند منطقه‌زمانی، بلوغ کرِیت‌ها)، نقشه مستعار، تأیید تمدید سرور قدیمی | رکورد تصمیم امضاشده |
| 0 | اسکلت مونوریپو، docker-compose توسعه، CI، مهاجرت‌های اولیه، راه‌اندازی سلامت | استک کامل بالای سر |
| B | هسته پلتفرم: چرخه حیات ربات‌ها، وبهوک، خط لوله آپدیت، کلاینت تلگرام، تنظیمات و قالب‌ها، موتور broadcast، Admin API، پوسته پنل، اتصال Core Platform | نخستین استقرار پشت nginx |
| C | B1 ارجال‌گیت: ماژول ارجال، آداپتورهای X/Y/Z، هاب اعضا، ایمپورت CSV، حالت observe | کات‌اور فوری‌ترین ربات |
| D | B2 و B3 اطلاع‌رسانی: phone_gate، /sendall و /delete، بررسی واجد شرایط بودن با تلاش‌های محدود | کات‌اور هر دو ربات |
| E | B4 اشتراک و B5 فن‌اوت: جریان خرید، تأیید امن پرداخت (تراکنش + قفل + گارد وضعیت)، اعتبار شنبه‌ها، رله سیگنال، ایمپورت‌های سنگین | توقف کرون‌های قدیمی هم‌زمان با کات‌اور |
| F | B6–B8 فید محتوا: پایپ‌لاین رسانه و ffmpeg، نوشتن در جداول فید Core Platform با همان ساختار ستون‌های قدیمی، پوش P1/P2، هاست رسانه + DNS | کات‌اور ربات‌به‌ربات |
| G | B9/B10 پشتیبانی تلفنی: OTP هش‌شده، محدودیت‌ها، نوشتن فقط پس از تأیید، تخصیص عامل کم‌بار | کات‌اور دو ربات پایانی |
| H | بستن پرونده: چرخش همه توکن‌ها و کلیدها (نشت در لاگ‌های قدیمی)، بایگانی و از رده خارجی سرور قدیمی، بازبینی حالت enforce برای B1 | تحویل نهایی و ران‌بوک‌ها |

رویه استاندارد کات‌اور هر ربات (بخش ۲۲.۲): استقرار، ثبت غیرفعال با توکن واقعی، پیکربندی، ایمپورت و تطبیق شمارش‌ها، اجرای آزمایشی روی توکن staging، توقف نویسنده قدیمی + ایمپورت دلتا، فعال‌سازی و بررسی getWebhookInfo؛ و rollback = بازگرداندن وبهوک به سرور قدیمی تا وقتی زنده است.

### ۲۴.۴ موارد نیازمند تأیید مالک (قبل از فاز مربوطه)

تمدید سرور قدیمی (فاز A)؛ متن و عدد مبلغ آغازین B1 (فاز C)؛ روشن بودن محافظت اعتبار B4 در برابر کیک B1 (فاز C)؛ روشن/خاموش بودن محدودیت نرخ UID در زمان کات‌اور (فاز C)؛ کادنس هفتگی اعتبار B4 (فاز E)؛ متن دکمه Rules و انتشار ویرایش‌ها در رله (فاز E)؛ ساخت B5 غیرفعال با کپی محافظت‌شده (فاز E)؛ DNS هاست رسانه و تأیید کپی ~۲۵ گیگابایت رسانه (فاز F)؛ شناسه محصول B9 و متن‌های پاسخ جدید (فاز G).

### ۲۴.۵ مهم‌ترین ریسک‌ها

**بتا بودن Laravel Rust** (منتشرشده ۲۰۲۶-۱۲-۰۱) مهم‌ترین ریسک است؛ با اسپایک‌های فاز A، پین‌کردن نسخه‌ها و مسیرهای جایگزین مستندشده کنترل می‌شود. ریسک‌های دیگر: نگهداشت درایور صف RabbitMQ (با مسیر جایگزین تست‌شده)، کرِیت‌های ۰.۱.۰ اسپتی (با فالبک برای هر کدام)، انقضای سرور قدیمی پیش از پایان فازها (وابسته به تمدید)، رد شدن IP سرور جدید توسط صرافی‌ها (الزام ثبت پیش از کات‌اور)، و شکستن URLهای رسانه (بازسازی همان URLها با کپی تأییدشده پیش از DNS). هیچ کدام ساختار معماری را زیر سؤال نمی‌برد و همه، مسیر کاهش مشخصی دارند.

---

*پایان برنامه — نسخه انگلیسی مبناست؛ هر تغییر پس از تأیید مالک، در هر دو زبان به‌روزرسانی می‌شود.*
