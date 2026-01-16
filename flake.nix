{
  description = "e# - ehash implementation for SV2 mining with ecash integration";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    # SV2 apps from our fork
    sv2-apps = {
      url = "github:PioneerHash/sv2-apps/ehash-dev";
      flake = false;
    };
  };

  outputs = { self, nixpkgs, flake-utils, rust-overlay, sv2-apps }:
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
          src = "${sv2-apps}/miner-apps";

          cargoLock = {
            lockFile = "${sv2-apps}/miner-apps/Cargo.lock";
            allowBuiltinFetchGit = true;
          };

          nativeBuildInputs = commonNativeBuildInputs;
          buildInputs = commonBuildInputs;

          buildType = "release";
          doCheck = false;

          meta = with pkgs.lib; {
            description = "SV2 miner applications (translator, jd-client)";
            license = with licenses; [ mit asl20 ];
          };
        };

        # Build sv2-apps pool-apps (pool_sv2)
        sv2PoolApps = pkgs.rustPlatform.buildRustPackage {
          pname = "sv2-pool-apps";
          version = "0.2.0";
          src = "${sv2-apps}/pool-apps";

          cargoLock = {
            lockFile = "${sv2-apps}/pool-apps/Cargo.lock";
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
        sv2TpVersion = "1.0.3";
        sv2Tp = let
          platformInfo = {
            "x86_64-linux" = {
              suffix = "x86_64-linux-gnu";
              hash = "sha256-NkLVTev2DnN88oKzRuXlU5wuEgkz/U2GTFWmkOeJzXg=";
            };
            "aarch64-linux" = {
              suffix = "aarch64-linux-gnu";
              hash = "sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="; # TODO: get real hash
            };
            "x86_64-darwin" = {
              suffix = "x86_64-apple-darwin";
              hash = "sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="; # TODO: get real hash
            };
            "aarch64-darwin" = {
              suffix = "arm64-apple-darwin";
              hash = "sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="; # TODO: get real hash
            };
          };
          info = platformInfo.${system} or (throw "Unsupported system: ${system}");
        in pkgs.stdenv.mkDerivation {
          pname = "sv2-tp";
          version = sv2TpVersion;

          src = pkgs.fetchurl {
            url = "https://github.com/stratum-mining/sv2-tp/releases/download/v${sv2TpVersion}/sv2-tp-${sv2TpVersion}-${info.suffix}.tar.gz";
            hash = info.hash;
          };

          dontBuild = true;
          dontFixup = true;

          unpackPhase = ''
            mkdir -p $out/bin
            tar -xzf $src
            cp sv2-tp-${sv2TpVersion}/bin/sv2-tp $out/bin/
            chmod +x $out/bin/sv2-tp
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

          cargoBuildFlags = [ "-p" "ehash-dev" ];

          meta = with pkgs.lib; {
            description = "Ehash - ecash mining integration";
            license = with licenses; [ mit asl20 ];
          };
        };

        # Script to check sv2-tp hash (for development)
        getSv2TpHash = pkgs.writeShellScriptBin "get-sv2tp-hash" ''
          VERSION="${sv2TpVersion}"
          OS=$(uname -s | tr '[:upper:]' '[:lower:]')
          ARCH=$(uname -m)

          case "$OS-$ARCH" in
            linux-x86_64)  SUFFIX="x86_64-linux-gnu" ;;
            linux-aarch64) SUFFIX="aarch64-linux-gnu" ;;
            darwin-x86_64) SUFFIX="x86_64-apple-darwin" ;;
            darwin-arm64)  SUFFIX="arm64-apple-darwin" ;;
          esac

          URL="https://github.com/stratum-mining/sv2-tp/releases/download/v$VERSION/sv2-tp-$VERSION-$SUFFIX.tar.gz"
          echo "Fetching hash for: $URL"
          nix-prefetch-url --type sha256 "$URL" 2>/dev/null | xargs nix hash to-sri --type sha256
        '';

      in
      {
        # Packages that can be built with `nix build`
        packages = {
          inherit sv2MinerApps sv2PoolApps sv2Tp ehash;
          default = ehash;

          # Combined package with all SV2 binaries
          sv2-all = pkgs.symlinkJoin {
            name = "sv2-all";
            paths = [ sv2MinerApps sv2PoolApps sv2Tp ];
          };
        };

        # Development shell - enter with `nix develop`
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
            curl

            # Bitcoin Core (for regtest)
            bitcoind

            # SV2 binaries (pre-built)
            sv2MinerApps
            sv2PoolApps
            sv2Tp

            # Process management
            procps
            which

            # Testing
            netcat-gnu

            # Helper scripts
            getSv2TpHash
          ];

          # Environment variables
          PKG_CONFIG_PATH = "${pkgs.openssl.dev}/lib/pkgconfig";
          OPENSSL_DIR = "${pkgs.openssl.dev}";
          OPENSSL_LIB_DIR = "${pkgs.openssl.out}/lib";
          OPENSSL_INCLUDE_DIR = "${pkgs.openssl.dev}/include";

          # Disable incremental compilation for faster clean builds
          CARGO_INCREMENTAL = "0";

          shellHook = ''
            echo ""
            echo "╔══════════════════════════════════════════════════════════════╗"
            echo "║           e# (ehash) Development Environment                 ║"
            echo "╚══════════════════════════════════════════════════════════════╝"
            echo ""
            echo "Rust:     $(rustc --version)"
            echo "Bitcoin:  $(bitcoind --version 2>&1 | head -1)"
            echo ""
            echo "SV2 binaries available:"
            echo "  ✓ translator_sv2  - SV1→SV2 translation proxy"
            echo "  ✓ jd_client_sv2   - Job Declarator Client"
            echo "  ✓ pool_sv2        - SV2 Mining Pool"
            echo "  ✓ sv2-tp          - Template Provider"
            echo ""
            echo "Quick commands:"
            echo "  just              - Show all available commands"
            echo "  just dev-up       - Start dev environment"
            echo "  just test         - Run tests"
            echo "  just build        - Build ehash crates"
            echo ""
          '';
        };

        # Minimal shell for CI (no pre-built sv2 binaries)
        devShells.ci = pkgs.mkShell {
          buildInputs = with pkgs; [
            rustToolchain
            pkg-config
            openssl
            openssl.dev
            just
            git
          ];

          PKG_CONFIG_PATH = "${pkgs.openssl.dev}/lib/pkgconfig";
          OPENSSL_DIR = "${pkgs.openssl.dev}";
          OPENSSL_LIB_DIR = "${pkgs.openssl.out}/lib";
          OPENSSL_INCLUDE_DIR = "${pkgs.openssl.dev}/include";
        };
      }
    );
}
