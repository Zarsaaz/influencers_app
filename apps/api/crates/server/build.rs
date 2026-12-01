// Re-embed migrations when a new file is added to `backend/migrations`
// (`sqlx::migrate!` only watches files that already existed at the last build).
fn main() {
    println!("cargo:rerun-if-changed=../../migrations");
}
