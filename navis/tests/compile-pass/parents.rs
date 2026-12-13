// A handler opened from a related list takes its parent, required or not; a copy's `create` and
// `store` take the record copied; a record's context says what the request does to it.
use laravel::model::{CreateBuilder, HasMany, UpdateBuilder, model};
use navis::{
    Action, Actions, Original, Done, Filled, Operation, PageContext, Parent, RecordContext, Resource, Values,
};
use serde::Serialize;

#[model]
#[derive(laravel::auth::Authenticatable)]
pub struct User {
    pub id: i64,
    #[serde(skip)]
    pub password: laravel::hash::PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<laravel::auth::RememberToken>,
}

#[model]
pub struct Customer {
    pub id: i64,
    pub currency: String,
    #[has_many]
    pub orders: HasMany<Order>,
}

#[model]
pub struct Order {
    pub id: i64,
    pub customer_id: i64,
    pub currency: String,
}

#[laravel::input(fills = Order)]
#[validate(anyone)]
pub struct StoreOrder {
    pub customer_id: i64,
}

pub struct Orders;

#[navis::resource]
impl Resource for Orders {
    type Model = Order;

    fn actions(actions: Actions<Order>) -> Actions<Order> {
        actions
            .row(Action::replicate())
            .row(Action::new("refund").run(
                async |cx: RecordContext<User, Order>, customer: Option<Parent<Customer>>| {
                    let from_orders = customer.as_ref().is_some_and(|customer| customer.lists(Customer::orders));
                    let deleting = matches!(cx.operation(), Operation::Delete(_));
                    Ok(Done::notice(if from_orders && !deleting { "Refunded" } else { "Kept" }))
                },
            ))
            .bulk(Action::new("close").run_many(
                async |_cx: PageContext<User>, _customer: Parent<Customer>, _orders: Vec<Order>| {
                    Ok(Done::notice("Closed"))
                },
            ))
    }

    async fn create(_cx: PageContext<User>, customer: Option<Parent<Customer>>, original: Option<Original<Order>>)
        -> navis::Result<impl Serialize> {
        let currency = original.map(|original| original.currency.clone()).or(customer.map(|customer| customer.into_record().currency));
        Ok(serde_json::json!({ "currency": currency }))
    }

    async fn store(
        _cx: PageContext<User>,
        customer: Parent<Customer>,
        _original: Original<Order>,
        _input: &StoreOrder,
        create: CreateBuilder<Order>,
    ) -> navis::Result<Order> {
        create.set(Order::currency, customer.currency.clone()).await
    }

    async fn edit(cx: RecordContext<User, Order>, _customer: Parent<Customer>) -> navis::Result<impl Serialize> {
        Ok(serde_json::json!({ "currency": cx.record().currency }))
    }

    async fn update(
        _cx: RecordContext<User, Order>,
        customer: Option<Parent<Customer>>,
        _input: &StoreOrder,
        update: UpdateBuilder<'_, Order>,
    ) -> navis::Result<()> {
        match customer {
            Some(customer) => update.set(Order::currency, customer.record().currency.clone()).await,
            None => update.await,
        }
    }

    async fn destroy(_cx: RecordContext<User, Order>, _customer: Option<Parent<Customer>>, order: Order) -> navis::Result<()> {
        order.delete().await
    }
}

/// A field's action takes the parent too.
fn suggest() -> impl navis::FieldAction<Order> {
    Action::new("suggest").run_form(
        async |customer: Option<Parent<Customer>>, _order: Option<Order>, _form: Values<Order>| {
            let currency = customer.map_or_else(|| "USD".to_owned(), |customer| customer.currency.clone());
            Ok(Filled::set(Order::currency, currency))
        },
    )
}

fn main() {
    let _ = suggest;
}

impl navis::PanelUser for User {
    fn name(&self) -> String {
        String::new()
    }
    fn email(&self) -> String {
        String::new()
    }
    fn can_access_panel(&self) -> bool {
        true
    }
}
