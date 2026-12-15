// Only bars stand on each other: a line has no `.stacked()`.
use navis::Page;
use navis::block::Chart;

pub struct Month {
    pub name: String,
    pub paid: f64,
    pub refunded: f64,
}

fn page(months: Vec<Month>) -> Page {
    Page::new("Sales").add(
        Chart::line("Sales", months, |month| month.name.clone())
            .series("Paid", |month| month.paid)
            .series("Refunded", |month| month.refunded)
            .stacked(),
    )
}

fn main() {}
