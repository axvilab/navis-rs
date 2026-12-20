//! The order users give the rows of a list: a record taken to another place in it.

use laravel::db::{Expr, IntoExpr, Values, col};
use laravel::model::UpdateBuilder;

use super::*;

/// Where a record goes in its list.
#[derive(Debug)]
pub(crate) enum Place {
    /// Before or after the record with this key.
    Before(String),
    After(String),
    /// Past the record above or below it that the user sees.
    Up,
    Down,
}

/// What moving a record did.
#[derive(Debug)]
pub(crate) enum Moved {
    Done,
    /// The list has no such record that the user sees, or its rows aren't theirs to order.
    Missing,
    /// The record it was to stand beside isn't in the list any more.
    Changed,
}

/// The positions records in an order get so that the one at `from` comes to stand at `to` among the
/// others: each record's place in the order and its new position, for those whose position changes.
/// `held` are the positions now, in that order, the empty ones last.
fn moved(held: &[Option<i64>], from: usize, to: usize) -> Vec<(usize, i64)> {
    if from == to || from >= held.len() || to >= held.len() {
        return Vec::new();
    }
    // Each gets a position of its own first, keeping the one it has where it can.
    let mut last: Option<i64> = None;
    let mut new: Vec<i64> = Vec::with_capacity(held.len());
    for position in held {
        let next = last.map_or(1, |last| last.saturating_add(1));
        let own = position.filter(|own| last.is_none_or(|last| *own > last));
        last = Some(own.unwrap_or(next));
        new.push(own.unwrap_or(next));
    }
    let places: Vec<usize> = (0..held.len()).filter(|place| *place != from).collect();
    let others: Vec<i64> = places.iter().map(|place| new[*place]).collect();
    new[from] = match (to.checked_sub(1).map(|before| others[before]), others.get(to)) {
        (before, None) => before.map_or(1, |before| before.saturating_add(1)),
        (before, Some(after)) => {
            let floor = before.unwrap_or(0.min(*after));
            let room = after.saturating_sub(floor);
            if room > 1 {
                floor + room / 2
            } else {
                // The rows with no gap between them, after it and before it: one of the two makes
                // way, the shorter, or the one that fills the place the record left.
                let run = |(one, other): (&i64, &i64)| other.checked_sub(*one) == Some(1);
                let below = 1 + others[to..]
                    .iter()
                    .zip(&others[to + 1..])
                    .take_while(|two| run(*two))
                    .count();
                let above = match to {
                    0 => None,
                    _ => {
                        let pairs = others[..to].iter().zip(&others[1..to]).rev();
                        let above = 1 + pairs.take_while(|two| run(*two)).count();
                        (above < to || others[0] > 1).then_some(above)
                    }
                };
                match above.filter(|above| *above < below || (*above == below && from < to)) {
                    Some(above) => {
                        places[to - above..to].iter().for_each(|place| new[*place] -= 1);
                        others[to - 1]
                    }
                    None => {
                        places[to..to + below].iter().for_each(|place| new[*place] += 1);
                        *after
                    }
                }
            }
        }
    };
    let changed = new.into_iter().enumerate();
    changed
        .filter(|(place, position)| held[*place] != Some(*position))
        .collect()
}

/// A record of a list being put in another order.
struct Line {
    key: String,
    position: Option<i64>,
    record: Record,
}

impl<R: Queries + Access + Writes + Relating> Handle<R> {
    /// The column that keeps the order of the rows, when users give them one and the user of
    /// `request` gets the column: not where the table, the form or the record's page keeps it from them.
    pub(super) fn row_order(&self, request: &Request) -> laravel::Result<Option<&crate::table::RowOrder<R::Model>>> {
        let Some(order) = &self.table.row_order else {
            return Ok(None);
        };
        let shape = Shape::new(&self.table, None, self.withheld(request, &self.table)?);
        if shape.withholds(order.column) || self.fields_withheld(request)?.has(order.column) {
            return Ok(None);
        }
        for detail in self.details().filter(|detail| detail.name == order.column) {
            if !detail.rules.let_in(request)? {
                return Ok(None);
            }
        }
        Ok(Some(order))
    }

    /// Gives the rows of `view`, the page `number` of a list, what moves them, when the list shows
    /// all of its records in the order users give them: a row whose record the user may change, or
    /// why they may not, when the policy says.
    pub(super) async fn move_rows(
        &self,
        request: &Request,
        (shape, state): (&Shape<'_, R::Model>, &ListState),
        (page, view): (&list::Page<R::Model>, &mut TableView),
        cx: &ViewContext<'_>,
    ) -> laravel::Result<()> {
        let Some(order) = self.row_order(request)? else {
            return Ok(());
        };
        if !shape.shows_all_by(order.column, state) {
            return Ok(());
        }
        let last = page.rows.len().saturating_sub(1);
        for (at, (row, record)) in view.rows.iter_mut().zip(&page.rows).enumerate() {
            let answer = self.answer(request, Operation::Update(record)).await?;
            if refusal::is_plain(&answer) {
                continue;
            }
            row.moves = Some(list::RowMove {
                url: format!("{}/{}/_move", cx.url, list::encode_segment(&row.key)),
                up: at > 0 || page.number > 1,
                down: at < last || page.has_more,
                refused: refusal::reason(&answer).map(|reason| cx.i18n.get(cx.lang, &reason, &[])),
            });
        }
        if view.rows.iter().any(|row| row.moves.is_some()) {
            view.moves = Some(list::Moves {
                first: (page.number - 1).saturating_mul(page.per_page).saturating_add(1),
                total: page.total,
            });
        }
        Ok(())
    }

    /// See [`AnyResource::move_row`].
    pub(super) async fn row_moved(
        &self,
        request: &Request,
        base: Option<Box<dyn Any + Send>>,
        key: &str,
        to: &Place,
    ) -> laravel::Result<Moved> {
        let Some(order) = self.row_order(request)? else {
            return Ok(Moved::Missing);
        };
        let base = match base {
            None => R::query(),
            Some(base) => match base.downcast::<Builder<R::Model>>() {
                Ok(base) => *base,
                Err(_) => return Err(laravel::abort(404)),
            },
        }
        .unordered();
        laravel::db::transaction(async |_| {
            let meta = <R::Model as Model>::META;
            // A write first, of no row: SQLite then holds other writers off from here on, where a
            // read would leave this one to fail if another came between.
            let none = R::query().filter(col(meta.key.name()).is_null());
            none.update_values(Values::new().set(order.column, col(order.column)))
                .await?;

            // Every record of the list, whoever sees it, locked in the order of their keys: two
            // moves at once wait for each other.
            let all = LinesAsked {
                all: true,
                lock: true,
                position: None,
            };
            let lines = self.lines_of(request, Box::new(base.clone()), all).await?;
            let mut lines: Vec<Line> = lines
                .into_iter()
                .map(|record| Line {
                    key: record.downcast_ref::<R::Model>().map(list::key_of).unwrap_or_default(),
                    position: number_of::<R::Model>(&record, order.column),
                    record,
                })
                .collect();
            lines.sort_by_key(|line| (line.position.is_none(), line.position));
            let seen = R::scoped_from(request, base.clone()).await?.pluck(meta.key).await?;
            let seen: HashSet<String> = seen.iter().map(ToString::to_string).collect();

            let of = |key: &str| lines.iter().position(|line| line.key == key && seen.contains(key));
            let Some(from) = of(key) else {
                return Ok(Moved::Missing);
            };
            let answer = self.line_answer(request, OfLine::Update(&lines[from].record)).await?;
            if !answer.allowed() {
                return Err(refusal::error(&answer));
            }
            let sees = |line: &Line| seen.contains(&line.key);
            // A place among the others: one after the record is one less without it.
            let (beside, after) = match to {
                Place::Before(other) => (of(other), false),
                Place::After(other) => (of(other), true),
                Place::Up => (lines[..from].iter().rposition(sees).or(Some(from)), false),
                Place::Down => {
                    let below = lines[from + 1..].iter().position(sees);
                    (below.map(|below| from + 1 + below).or(Some(from)), true)
                }
            };
            let Some(beside) = beside else {
                return Ok(Moved::Changed);
            };
            let to = match beside.cmp(&from) {
                std::cmp::Ordering::Less => beside + usize::from(after),
                std::cmp::Ordering::Equal => from,
                std::cmp::Ordering::Greater => beside - usize::from(!after),
            };
            let held: Vec<Option<i64>> = lines.iter().map(|line| line.position).collect();
            let mut own = None;
            // The others by how far they go, so those that make way go with one query.
            let mut shifts = BTreeMap::new();
            for (place, position) in moved(&held, from, to) {
                let Some(key) = R::parse_key(&lines[place].key) else {
                    continue;
                };
                match held[place] {
                    _ if place == from => own = Some(position),
                    Some(held) => shifts.entry(position - held).or_insert_with(Vec::new).push(key),
                    None => set_aside::<R>(order.column, vec![key], position.into_expr()).await?,
                }
            }
            for (by, keys) in shifts {
                set_aside::<R>(order.column, keys, col(order.column) + by).await?;
            }
            if let Some(position) = own {
                let Ok(mut record) = lines.swap_remove(from).record.downcast::<R::Model>() else {
                    return Ok(Moved::Missing);
                };
                order
                    .place
                    .place(UpdateBuilder::new(record.as_mut()), position)?
                    .await?;
            }
            Ok(Moved::Done)
        })
        .await
    }
}

/// Gives the records `keys` another `position`, and nothing else: their place changed, not they, so
/// `updated_at` stays, and no hooks or events run.
async fn set_aside<R: Queries>(
    column: &'static str,
    keys: Vec<<R::Model as Model>::Key>,
    position: Expr,
) -> laravel::Result<()> {
    let meta = <R::Model as Model>::META;
    let mut values = Values::new().set(column, position);
    if let Some(stamp) = &meta.updated_at {
        values = values.set(stamp.name, col(stamp.name));
    }
    for keys in keys.chunks(500) {
        let rows = R::query().filter(col(meta.key.name()).is_in(keys.to_vec()));
        rows.update_values(values.clone()).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::moved;

    /// The order `held` is in once the record at `from` stands at `to`, by the positions it gets.
    fn after(held: &[Option<i64>], from: usize, to: usize) -> (Vec<usize>, usize) {
        let changes = moved(held, from, to);
        let mut positions = held.to_vec();
        for (place, position) in &changes {
            positions[*place] = Some(*position);
        }
        let mut order: Vec<usize> = (0..held.len()).collect();
        order.sort_by_key(|place| (positions[*place].is_none(), positions[*place]));
        (order, changes.len())
    }

    #[test]
    fn every_move_gives_the_order_asked_for() {
        let lists: [&[Option<i64>]; 9] = [
            &[Some(1), Some(2), Some(3), Some(4), Some(5), Some(6)],
            &[Some(0), Some(1), Some(2), Some(3)],
            &[Some(-2), Some(-1), Some(0), Some(1)],
            &[Some(1), Some(2), Some(5), Some(6), Some(7), Some(9)],
            &[Some(10), Some(20), Some(30)],
            &[Some(0), Some(0), Some(0), Some(0)],
            &[None, None, None],
            &[Some(1), Some(2), Some(2), Some(7), None, None],
            &[Some(3), Some(4)],
        ];
        for held in lists {
            for from in 0..held.len() {
                for to in 0..held.len() {
                    let mut wanted: Vec<usize> = (0..held.len()).filter(|place| *place != from).collect();
                    wanted.insert(to, from);
                    assert_eq!(after(held, from, to).0, wanted, "{held:?}: {from} to {to}");
                }
            }
        }
    }

    #[test]
    fn as_few_rows_as_it_takes_change() {
        let full: Vec<Option<i64>> = (1..=100).map(Some).collect();
        let changes = |held: &[Option<i64>], from, to| after(held, from, to).1;
        assert_eq!(changes(&full, 0, 99), 1, "there is always room at the end");
        assert_eq!(changes(&full, 99, 0), 100, "the first place is everybody's");
        assert_eq!(changes(&full, 40, 41), 2, "neighbours change places");
        assert_eq!(changes(&full, 41, 40), 2);
        assert_eq!(changes(&full, 0, 98), 2, "the one after it makes way, not all before");
        assert_eq!(changes(&full, 10, 10), 0);
        let gaps: Vec<Option<i64>> = (1..=100).map(|place| Some(place * 10)).collect();
        assert_eq!(changes(&gaps, 99, 0), 1);
        assert_eq!(changes(&gaps, 5, 50), 1);
        // Neighbours keep to the positions they had.
        assert_eq!(moved(&full[..3], 0, 1), [(0, 2), (1, 1)]);
        assert_eq!(moved(&full[..3], 2, 1), [(1, 3), (2, 2)]);
    }

    #[test]
    fn equal_and_empty_positions_are_numbered_once() {
        let held = [Some(1), Some(2), None, None];
        assert_eq!(moved(&held, 3, 2), [(2, 4), (3, 3)]);
        // Nothing changes while nothing moves.
        assert_eq!(moved(&held, 2, 2), []);
        assert_eq!(moved(&[Some(0); 3], 0, 2), [(0, 3), (1, 1), (2, 2)]);
    }
}
