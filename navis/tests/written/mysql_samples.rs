use laravel::http::Request;
use laravel::numeric::Decimal;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, Time};
use laravel::validation::{DatabaseRules, Rule, Rules, ValidatesRequest};
use navis::Resource;

use crate::models::MysqlSample;

#[laravel::input(fills = MysqlSample)]
pub struct StoreMysqlSample {
    #[validate(required, max_length(80))]
    pub name: String,
    #[validate(required, max_length(255))]
    pub slug: String,
    #[validate(required, max_length(2))]
    pub country: String,
    #[validate(max_length(255))]
    pub r#type: Option<String>,
    pub code: Option<Uuid>,
    #[validate(required)]
    pub body: String,
    pub notes: Option<String>,
    pub count: i32,
    pub views: Option<i64>,
    pub rank: i16,
    #[validate(min_value(0))]
    pub stock: i32,
    pub ratio: f64,
    pub weight: Option<f64>,
    pub price: Decimal,
    pub old_price: Option<Decimal>,
    pub is_open: bool,
    pub is_checked: Option<bool>,
    #[validate(required, one_of(["draft", "on sale"]))]
    pub status: String,
    // `labels` (json): add it with the type your form takes.
    // `photo` (blob): add it with the type your form takes.
    pub born_on: Option<Date>,
    pub opens_at: Option<Time>,
    pub seen_at: Timestamp,
    pub meets_at: Option<Timestamp>,
    pub year: i32,
    #[validate(exists("users", "id"))]
    pub author_id: i64,
}

impl ValidatesRequest for StoreMysqlSample {
    async fn authorize(_request: &Request) -> laravel::Result<bool> {
        Ok(true)
    }

    async fn rules(&self, request: &Request, rules: Rules) -> laravel::Result<Rules> {
        // The record being changed keeps its own value; a new one has no key.
        let key: Option<i64> = request.route_as("key")?;
        Ok(rules
            .field("slug", [Rule::unique(MysqlSample::slug).ignore(key)])
            .field("code", [Rule::unique(MysqlSample::code).ignore(key)]))
    }
}

pub struct MysqlSamples;

#[navis::resource(input = StoreMysqlSample)]
impl Resource for MysqlSamples {
    type Model = MysqlSample;
}
