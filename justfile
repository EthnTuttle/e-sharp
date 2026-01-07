# ehash-impl task runner

# Default recipe
default:
    @just --list

# Build all crates
build:
    cargo build --workspace

# Build in release mode
build-release:
    cargo build --workspace --release

# Run all tests
test:
    cargo test --workspace

# Run integration tests
test-integration:
    cargo test --workspace --test '*'

# Run clippy lints
lint:
    cargo clippy --workspace --all-targets -- -D warnings

# Format code
fmt:
    cargo fmt --all

# Check formatting
fmt-check:
    cargo fmt --all -- --check

# Start local dev environment
dev-up:
    cargo run -p ehash-dev -- up

# Stop local dev environment
dev-down:
    cargo run -p ehash-dev -- down

# View dev environment logs
dev-logs:
    cargo run -p ehash-dev -- logs

# Sync all forks with upstream
sync-forks:
    ./scripts/sync-forks.sh

# Run full CI check locally
ci: fmt-check lint test

# Clean build artifacts
clean:
    cargo clean

# Generate documentation
docs:
    cargo doc --workspace --no-deps --open
