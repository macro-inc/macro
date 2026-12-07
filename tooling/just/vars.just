# Variables the root justfile and its modules share. Each module is its own
# scope, so a module that needs one imports this file.

# The xtask_local crate owns all local/dev orchestration; recipes are thin
# delegates. They target xtask_local directly (rather than the `cargo x`
# launcher) so the `local-stack` feature — off by default so bare CI builds
# skip librdkafka — can be enabled to turn on the Kafka topic provisioning that
# run-local needs. Its own target dir, so `just run_local status` answers at once
# while a service build holds the main one's lock (the flag rather than
# CARGO_TARGET_DIR, which xtask's own child cargo builds would inherit).
xtask := "cargo run --quiet --manifest-path Cargo.toml --target-dir target/xtask -p xtask_local --features local-stack --"
compose := "docker compose --project-directory . -f docker/docker-compose.yml"
database_compose := "docker compose -f docker/docker-compose-databases.yml"
