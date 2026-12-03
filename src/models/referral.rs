use laravel::model::{BelongsTo, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{Bot, Subscriber};

/// A referral link between two subscribers of one bot: `referrer` invited `invited`.
#[model]
pub struct Referral {
    pub id: i64,
    pub bot_id: i64,
    pub referrer_id: i64,
    pub invited_id: i64,
    #[default]
    pub credited_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub bot: BelongsTo<Bot>,
    #[belongs_to]
    pub referrer: BelongsTo<Subscriber>,
    #[belongs_to]
    pub invited: BelongsTo<Subscriber>,
}

#[factory(Referral)]
pub struct ReferralFactory;

impl ReferralFactory {
    /// The definition satisfies the macro's completeness check, but a referral is only
    /// meaningful when both parties subscribe to the same bot. Callers should always
    /// override all three parents with `for_`, sharing one `Bot` instance — the tests
    /// in `tests/models_bots.rs` do exactly that.
    fn definition(_fake: &mut laravel::model::Faker) -> impl IntoCreate<Referral> {
        create!(Referral {
            bot: Bot::factory(),
            referrer: Subscriber::factory(),
            invited: Subscriber::factory(),
        })
    }
}
