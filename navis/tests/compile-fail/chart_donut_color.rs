// A donut's slices take a colour each; its series has none of its own.
use navis::Page;
use navis::block::Chart;

pub struct Month {
    pub name: String,
    pub paid: f64,
    pub refunded: f64,
}

fn page(months: Vec<Month>) -> Page {
    Page::new("Sales").add(
        Chart::donut("Sales", months, |month| month.name.clone())
            .series("Paid", |month| month.paid)
            .color(navis::Color::Success),
    )
}

fn main() {}
