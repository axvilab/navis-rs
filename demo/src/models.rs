use laravel::Enum;
use laravel::auth::{Authenticatable, RememberToken};
use laravel::hash::PasswordHash;
use laravel::model::model;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

/// Someone who may sign in. Only admins may enter the panel.
#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    #[default]
    pub is_admin: bool,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl navis::PanelUser for User {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn email(&self) -> String {
        self.email.clone()
    }

    fn can_access_panel(&self) -> bool {
        self.is_admin
    }
}

/// Something the shop sells.
#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
    pub sku: String,
    pub category: Category,
    pub price_cents: i64,
    #[default]
    pub stock: i32,
    pub status: Status,
    #[default]
    pub is_featured: bool,
    pub released_on: Option<Date>,
    pub photo: Option<String>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
pub enum Category {
    Rope,
    Anchors,
    Navigation,
    Safety,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Active,
    Draft,
    Archived,
}
