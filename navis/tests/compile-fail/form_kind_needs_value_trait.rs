// A plugin's field option for whole numbers, on a field of text: the bound names what is missing.
#![allow(dead_code, unused_imports)]
use laravel::model::{BelongsTo, BelongsToMany, model};
use navis::{Columns, Complete, Currency, Empty, LabelPosition, Place, RecordView, Table};
use navis::kind::{Control, FieldContext, FieldKind};
use navis::{Form, InputForm};

#[model]
pub struct Customer {
    pub id: i64,
    pub name: String,
}

#[model]
pub struct Tag {
    pub id: i64,
    pub name: String,
}

#[model]
pub struct Order {
    pub id: i64,
    pub number: String,
    pub customer_id: i64,
    pub total_cents: i64,
    #[belongs_to]
    pub customer: BelongsTo<Customer>,
    #[belongs_to_many(table = "order_tags")]
    pub tags: BelongsToMany<Tag>,
}

#[laravel::input(fills = Order)]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct StoreOrder {
    pub number: String,
    pub customer_id: i64,
    pub total_cents: i64,
}

pub struct Thousands;

pub struct Stars;

impl<T: navis::WholeNumber> FieldKind<T> for Stars {
    fn control(&self, _cx: &FieldContext<'_>) -> Control {
        Control::number()
    }
}

pub trait StarFields<T> {
    fn stars(self) -> Self
    where
        T: navis::WholeNumber;
}

impl<M: laravel::model::Model, C: navis::form::cursor::FieldCursor<Value = T>, T, I> StarFields<T> for Form<M, C, I> {
    fn stars(self) -> Self
    where
        T: navis::WholeNumber,
    {
        self.kind(Stars)
    }
}

fn form(form: Form<Order>) -> Form<Order, impl Complete> {
    form.field(Order::number).stars()
}

fn main() {}
