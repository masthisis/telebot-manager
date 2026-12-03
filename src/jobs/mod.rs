//! Background jobs. `outbound` carries every Telegram send, rate-limited per bot;
//! `default` will carry referral rechecks, imports, kicks and invites (spec 2.1).

pub mod delete_broadcast_messages;
pub mod send_broadcast_chunk;
