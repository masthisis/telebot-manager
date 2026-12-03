use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::Bot;

#[model]
pub struct Subscriber {
    pub id: i64,
    pub bot_id: i64,
    pub tg_user_id: i64,
    #[default]
    pub username: Option<String>,
    #[default]
    pub first_name: Option<String>,
    #[default]
    pub last_name: Option<String>,
    #[default]
    pub is_blocked: bool,
    #[default]
    pub last_seen_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub bot: BelongsTo<Bot>,
}

#[factory(Subscriber)]
pub struct SubscriberFactory;

impl SubscriberFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Subscriber> {
        let tg_user_id = fake.number(1_000_000..=9_999_999);

        create!(Subscriber {
            bot: Bot::factory(),
            tg_user_id,
        })
    }
}
