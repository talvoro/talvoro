// `sqlx::migrate!` embeds the files in `migrations/` at compile time; rebuild when they change.
fn main() {
    println!("cargo:rerun-if-changed=../../migrations");
}
