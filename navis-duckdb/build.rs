//! Tells the conformance suite, which `navis` runs too, that it runs here, with DuckDB.

fn main() {
    println!("cargo::rustc-check-cfg=cfg(navis_duckdb)");
    println!("cargo::rustc-cfg=navis_duckdb");
}
