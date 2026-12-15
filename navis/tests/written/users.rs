use laravel::hash::Password;
use laravel::http::Request;
use laravel::validation::{DatabaseRules, Rule, Rules, Sometimes, ValidatesRequest};
use navis::Resource;

use crate::models::User;

#[laravel::input(fills = User)]
pub struct StoreUser {
    #[validate(required)]
    pub name: String,
    #[validate(required)]
    pub email: String,
    pub is_admin: bool,
    pub is_clerk: bool,
    #[validate(required, password)]
    pub password: Sometimes<Password>,
}

impl ValidatesRequest for StoreUser {
    async fn authorize(_request: &Request) -> laravel::Result<bool> {
        Ok(true)
    }

    async fn rules(&self, request: &Request, rules: Rules) -> laravel::Result<Rules> {
        // The record being changed keeps its own value; a new one has no key.
        let key: Option<i64> = request.route_as("key")?;
        Ok(rules.field("email", [Rule::unique(User::email).ignore(key)]))
    }
}

pub struct Users;

#[navis::resource(input = StoreUser)]
impl Resource for Users {
    type Model = User;
}
