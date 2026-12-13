// A colour in a `const` that isn't written `#rgb` or `#rrggbb` doesn't compile.
use navis::theme::Rgb;

const BRAND: Rgb = Rgb::hex("#12345g");

fn main() {
    let _ = BRAND;
}
