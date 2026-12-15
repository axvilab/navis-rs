use laravel::http::Request;
use laravel::numeric::Decimal;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, Time};
use laravel::validation::{DatabaseRules, Rule, Rules, ValidatesRequest};
use navis::Resource;

use crate::models::SqliteSample;

#[laravel::input(fills = SqliteSample)]
pub struct StoreSqliteSample {
    #[validate(required)]
    pub name: String,
    #[validate(required)]
    pub slug: String,
    #[validate(required)]
    pub country: String,
    pub r#type: Option<String>,
    pub code: Option<String>,
    #[validate(required)]
    pub body: String,
    pub notes: Option<String>,
    pub count: i64,
    pub views: Option<i64>,
    pub rank: i64,
    pub stock: i64,
    pub ratio: f64,
    pub weight: Option<f64>,
    pub price: Decimal,
    pub old_price: Option<Decimal>,
    pub is_open: bool,
    pub is_checked: Option<bool>,
    #[validate(required)]
    pub status: String,
    pub labels: Option<String>,
    // `photo` (BLOB): add it with the type your form takes.
    pub born_on: Option<Date>,
    pub opens_at: Option<Time>,
    pub seen_at: Timestamp,
    pub meets_at: Option<Timestamp>,
    pub year: i64,
    #[validate(exists("users", "id"))]
    pub author_id: i64,
}

impl ValidatesRequest for StoreSqliteSample {
    async fn authorize(_request: &Request) -> laravel::Result<bool> {
        Ok(true)
    }

    async fn rules(&self, request: &Request, rules: Rules) -> laravel::Result<Rules> {
        // The record being changed keeps its own value; a new one has no key.
        let key: Option<i64> = request.route_as("key")?;
        Ok(rules
            .field("slug", [Rule::unique(SqliteSample::slug).ignore(key)])
            .field("code", [Rule::unique(SqliteSample::code).ignore(key)]))
    }
}

pub struct SqliteSamples;

#[navis::resource(input = StoreSqliteSample)]
impl Resource for SqliteSamples {
    type Model = SqliteSample;
}
