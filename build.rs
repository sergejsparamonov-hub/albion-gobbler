fn main() {
    // Embed icon + "run as administrator" manifest only in release builds,
    // so `cargo test` / debug builds can still run without elevation.
    if std::env::var("PROFILE").as_deref() == Ok("release") {
        embed_resource::compile("app.rc", embed_resource::NONE).manifest_required().unwrap();
    }
}
