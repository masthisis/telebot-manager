# Changelog

All notable changes to this project are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the
project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-12-04

First working release of the rebuilt bot-management platform: a single pure-Rust
Laravel Rust application — no PHP anywhere.

### Added

- **Telegram gateway** (`src/telegram`): typed Bot API client over the framework
  HTTP client — `getMe`, `sendMessage`, `copyMessage`, `forwardMessage`,
  `answerCallbackQuery`, `getUpdates` long-poll with flat query encoding,
  `setWebhook`/`deleteWebhook`/`getWebhookInfo`, `deleteMessage`. API base URL is
  overridable for tests and proxies.
- **Domain models**: `Bot` (token encrypted at rest, six-family `ModuleKey`,
  JSONB settings incl. per-bot webhook secret), `Subscriber` (unique per bot +
  Telegram user, block tracking), `Referral`, `Broadcast`, `BroadcastRecipient`;
  forward-only migrations, factories.
- **Update intake**: `POST /api/telegram/webhook/{slug}` with constant-time
  per-bot secret verification, subscriber sync (block/unblock from
  `my_chat_member`), enum-dispatch module registry over the six families
  (referral, announcement, subscription, fanout, content feed, phone support),
  shared `bots::intake::process` core also used by the poller. Module errors are
  logged and answered 200 so poison updates never loop.
- **Broadcast pipeline**: `bots::broadcast::start` records per-recipient rows and
  dispatches `SendBroadcastChunk` jobs in chunks of 25 onto the `outbound` queue;
  `DeleteBroadcastMessages` unsends broadcasts recipient-by-recipient (fixing the
  legacy bot+message-id matching defect); `bots:broadcast` console command.
- **Bot tooling**: `bots:register` (live token validation via `getMe`, encrypted
  storage, webhook secret generation, webhook registration/drop, slug-conflict
  protection) and `bots:poll` development long-poll loop.
- **Admin panel**: session-authenticated, server-rendered, RTL Persian UI —
  login/logout, dashboard counters, bot CRUD with per-bot settings, broadcast
  history and creation. Bot tokens are encrypted at rest and never rendered.
- **CI/CD**: Conventional-Commit PR title lint, Rust fmt/clippy/test with
  Postgres service, frontend typecheck/lint/build, live-Bot-API E2E smoke job
  (secrets-protected), tag-triggered release workflow building release artifacts
  with checksums.
- **Tests**: unit (command parsing, secret verification), feature (webhook
  intake per family, subscriber lifecycle, broadcast jobs, tooling, admin
  panel), live E2E smoke — all green in CI.

### Security

- Bot tokens are AES-256 encrypted at rest and never logged, rendered, or sent
  anywhere except the Bot API call path.
- Webhook intake rejects missing/invalid secrets with 401 and unknown/inactive
  bots with 404; comparisons are constant time.

[Unreleased]: https://github.com/masthisis/telebot-manager/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/masthisis/telebot-manager/releases/tag/v0.1.0
