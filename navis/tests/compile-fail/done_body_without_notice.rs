// A second line belongs to a notice, not to what an action did.
use navis::Done;

fn main() {
    let _ = Done::notice("Archived").body("Archived products stay out of the shop.");
}
