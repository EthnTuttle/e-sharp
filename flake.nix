{
  description = "e# - ehash implementation for SV2 mining with ecash integration";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { self, nixpkgs, flake-utils, rust-overlay }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        overlays = [ (import rust-overlay) ];
        pkgs = import nixpkgs {
          inherit system overlays;
        };

        # Use Rust 1.85 from rust-toolchain.toml
        rustToolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;

        # Common build inputs for Rust projects
        commonBuildInputs = with pkgs; [
          pkg-config
          openssl
          openssl.dev
        ];

        # Common native build inputs
        commonNativeBuildInputs = with pkgs; [
          rustToolchain
          pkg-config
        ];

        # Build sv2-apps miner-apps (translator_sv2, jd_client_sv2)
        sv2MinerApps = pkgs.rustPlatform.buildRustPackage {
          pname = "sv2-miner-apps";
          version = "2.0.0";
          src = ./forks/sv2-apps/miner-apps;

          cargoLock = {
            lockFile = ./forks/sv2-apps/miner-apps/Cargo.lock;
            allowBuiltinFetchGit = true;
          };

          nativeBuildInputs = commonNativeBuildInputs;
          buildInputs = commonBuildInputs;

          # Build in release mode
          buildType = "release";

          # Skip tests for now (they may require network)
          doCheck = false;

          meta = with pkgs.lib; {
            description = "SV2 miner applications (translator, jd-client)";
            license = with licenses; [ mit asl20 ];
          };
        };

        # Build sv2-apps pool-apps (pool_sv2)
        # Note: jd-server is excluded from the workspace in pool-apps
        sv2PoolApps = pkgs.rustPlatform.buildRustPackage {
          pname = "sv2-pool-apps";
          version = "0.2.0";
          src = ./forks/sv2-apps/pool-apps;

          cargoLock = {
            lockFile = ./forks/sv2-apps/pool-apps/Cargo.lock;
            allowBuiltinFetchGit = true;
          };

          nativeBuildInputs = commonNativeBuildInputs;
          buildInputs = commonBuildInputs;

          buildType = "release";
          doCheck = false;

          meta = with pkgs.lib; {
            description = "SV2 pool application";
            license = with licenses; [ mit asl20 ];
          };
        };

        # Download sv2-tp (Template Provider) binary
        # This is a pre-built binary from stratum-mining/sv2-tp releases
        sv2Tp = let
          version = "1.0.3";
          platformInfo = {
            "x86_64-linux" = {
              suffix = "x86_64-linux-gnu";
              sha256 = "sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="; # TODO: update
            };
            "aarch64-linux" = {
              suffix = "aarch64-linux-gnu";
              sha256 = "sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="; # TODO: update
            };
            "x86_64-darwin" = {
              suffix = "x86_64-apple-darwin";
              sha256 = "sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="; # TODO: update
            };
            "aarch64-darwin" = {
              suffix = "arm64-apple-darwin";
              sha256 = "sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="; # TODO: update
            };
          };
          info = platformInfo.${system} or platformInfo."x86_64-linux";
        in pkgs.stdenv.mkDerivation {
          pname = "sv2-tp";
          inherit version;

          src = pkgs.fetchurl {
            url = "https://github.com/stratum-mining/sv2-tp/releases/download/v${version}/sv2-tp-${version}-${info.suffix}.tar.gz";
            sha256 = info.sha256;
          };

          # Skip for now - we'll use manual download in dev shell
          # This is a placeholder for when we have proper hashes
          dontBuild = true;
          dontFixup = true;

          installPhase = ''
            mkdir -p $out/bin
            tar -xzf $src -C $out
            mv $out/sv2-tp-${version}/bin/sv2-tp $out/bin/ || true
          '';

          meta = with pkgs.lib; {
            description = "SV2 Template Provider";
            license = with licenses; [ mit asl20 ];
            platforms = platforms.unix;
          };
        };

        # Build ehash workspace
        ehash = pkgs.rustPlatform.buildRustPackage {
          pname = "ehash";
          version = "0.1.0";
          src = ./.;

          cargoLock = {
            lockFile = ./Cargo.lock;
            allowBuiltinFetchGit = true;
          };

          nativeBuildInputs = commonNativeBuildInputs;
          buildInputs = commonBuildInputs;

          buildType = "release";
          doCheck = false;

          # Only build the ehash-dev binary for now
          cargoBuildFlags = [ "-p" "ehash-dev" ];

          meta = with pkgs.lib; {
            description = "Ehash - ecash mining integration";
            license = with licenses; [ mit asl20 ];
          };
        };

      in
      {
        # Packages that can be built
        packages = {
          inherit sv2MinerApps sv2PoolApps ehash;
          default = ehash;
        };

        # Development shell
        devShells.default = pkgs.mkShell {
          buildInputs = with pkgs; [
            # Rust toolchain
            rustToolchain

            # Build dependencies
            pkg-config
            openssl
            openssl.dev

            # Development tools
            just
            git
            jq

            # Bitcoin Core (for regtest)
            bitcoind

            # Process management
            procps
            which

            # Optional: for integration tests
            netcat-gnu
          ];

          # Set environment variables for finding dependencies
          PKG_CONFIG_PATH = "${pkgs.openssl.dev}/lib/pkgconfig";
          OPENSSL_DIR = "${pkgs.openssl.dev}";
          OPENSSL_LIB_DIR = "${pkgs.openssl.out}/lib";
          OPENSSL_INCLUDE_DIR = "${pkgs.openssl.dev}/include";

          shellHook = ''
            echo ""
            echo "=== e# (ehash) Development Environment ==="
            echo ""
            echo "Rust: $(rustc --version)"
            echo "Bitcoin Core: $(bitcoind --version | head -1)"
            echo ""
            echo "Available commands:"
            echo "  cargo build             - Build all crates"
            echo "  cargo test              - Run tests"
            echo "  cargo run -p ehash-dev  - Run the dev environment manager"
            echo ""
            echo "To start the dev environment:"
            echo "  1. Build sv2-apps: cd forks/sv2-apps/miner-apps && cargo build --release"
            echo "  2. Build sv2-apps: cd forks/sv2-apps/pool-apps && cargo build --release"
            echo "  3. Add to PATH: export PATH=\"\$PWD/forks/sv2-apps/miner-apps/target/release:\$PWD/forks/sv2-apps/pool-apps/target/release:\$PATH\""
            echo "  4. Download sv2-tp from: https://github.com/stratum-mining/sv2-tp/releases"
            echo "  5. Run: cargo run -p ehash-dev -- up"
            echo ""
            echo "Note: sv2-tp (Template Provider) must be downloaded separately."
            echo "      See: https://github.com/stratum-mining/sv2-tp/releases"
            echo ""
          '';
        };

        # Development shell with all binaries pre-built
        devShells.full = pkgs.mkShell {
          buildInputs = with pkgs; [
            # Rust toolchain
            rustToolchain

            # Build dependencies
            pkg-config
            openssl
            openssl.dev

            # Development tools
            just
            git
            jq

            # Bitcoin Core
            bitcoind

            # SV2 apps (from our builds)
            sv2MinerApps
            sv2PoolApps

            # Process management
            procps
            which
            netcat-gnu
          ];

          PKG_CONFIG_PATH = "${pkgs.openssl.dev}/lib/pkgconfig";
          OPENSSL_DIR = "${pkgs.openssl.dev}";
          OPENSSL_LIB_DIR = "${pkgs.openssl.out}/lib";
          OPENSSL_INCLUDE_DIR = "${pkgs.openssl.dev}/include";

          shellHook = ''
            echo ""
            echo "=== e# (ehash) Full Development Environment ==="
            echo ""
            echo "All SV2 binaries are available:"
            echo "  - bitcoind: $(which bitcoind)"
            echo "  - translator_sv2: $(which translator_sv2 2>/dev/null || echo 'not found')"
            echo "  - jd_client_sv2: $(which jd_client_sv2 2>/dev/null || echo 'not found')"
            echo "  - pool_sv2: $(which pool_sv2 2>/dev/null || echo 'not found')"
            echo ""
            echo "Note: sv2-tp (Template Provider) must be downloaded separately."
            echo "      See: https://github.com/stratum-mining/sv2-tp/releases"
            echo ""
          '';
        };
      }
    );
}
