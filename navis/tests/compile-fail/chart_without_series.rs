// A chart needs something to draw of each row: one with no `.series(..)` isn't a block.
use navis::Page;
use navis::block::Chart;

pub struct Month {
    pub name: String,
    pub paid: f64,
    pub refunded: f64,
}

fn page(months: Vec<Month>) -> Page {
    Page::new("Sales").add(
        Chart::bar("Sales", months, |month| month.name.clone()),
    )
}

fn main() {}
