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

        # Download Bitcoin Core v30+ with multiprocess/IPC support
        bitcoinCoreVersion = "30.0";
        bitcoinCoreWithIpc = let
          platformInfo = {
            "x86_64-linux" = {
              suffix = "x86_64-linux-gnu";
              hash = "sha256-VffZ6ZuOLU4OGTsvAnVQHm2cHr0pytvqag2kioWH4+A=";
            };
            "aarch64-linux" = {
              suffix = "aarch64-linux-gnu";
              hash = "sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
            };
            "x86_64-darwin" = {
              suffix = "x86_64-apple-darwin";
              hash = "sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
            };
            "aarch64-darwin" = {
              suffix = "arm64-apple-darwin";
              hash = "sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
            };
          };
          info = platformInfo.${system} or (throw "Unsupported system: ${system}");
        in pkgs.stdenv.mkDerivation {
          pname = "bitcoin-core-ipc";
          version = bitcoinCoreVersion;

          src = pkgs.fetchurl {
            url = "https://bitcoincore.org/bin/bitcoin-core-${bitcoinCoreVersion}/bitcoin-${bitcoinCoreVersion}-${info.suffix}.tar.gz";
            hash = info.hash;
          };

          dontBuild = true;
          sourceRoot = ".";

          nativeBuildInputs = [ pkgs.autoPatchelfHook ];
          buildInputs = [ pkgs.stdenv.cc.cc.lib ];

          installPhase = ''
            mkdir -p $out/bin
            tar -xzf $src
            # bitcoin-node is in libexec for multiprocess support
            cp bitcoin-${bitcoinCoreVersion}/bin/bitcoin-cli $out/bin/
            if [ -f bitcoin-${bitcoinCoreVersion}/libexec/bitcoin-node ]; then
              cp bitcoin-${bitcoinCoreVersion}/libexec/bitcoin-node $out/bin/
            fi
            # Also include regular binaries
            cp bitcoin-${bitcoinCoreVersion}/bin/bitcoind $out/bin/ || true
          '';

          meta = with pkgs.lib; {
            description = "Bitcoin Core with IPC/multiprocess support";
            license = licenses.mit;
            platforms = platforms.unix;
          };
        };

        # Download sv2-tp (Template Provider) binary
        sv2TpVersion = "1.0.5";
        sv2Tp = let
          platformInfo = {
            "x86_64-linux" = {
              suffix = "x86_64-linux-gnu";
              hash = "sha256-CaBLnVsXs9JcLSqYmcjsg4NU5SAOmvPf/yweZFAh480=";
            };
            "aarch64-linux" = {
              suffix = "aarch64-linux-gnu";
              hash = "sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
            };
            "x86_64-darwin" = {
              suffix = "x86_64-apple-darwin";
              hash = "sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
            };
            "aarch64-darwin" = {
              suffix = "arm64-apple-darwin";
              hash = "sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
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
          sourceRoot = ".";

          installPhase = ''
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

      in
      {
        # Development shell - enter with `nix develop`
        devShells.default = pkgs.mkShell {
          buildInputs = with pkgs; [
            # Rust toolchain
            rustToolchain

            # Build dependencies
            pkg-config
            openssl
            openssl.dev
            capnproto

            # Development tools
            just
            git
            jq
            curl

            # Bitcoin Core with IPC support (for sv2-tp)
            bitcoinCoreWithIpc

            # SV2 Template Provider (pre-built)
            sv2Tp

            # Process management
            procps
            which

            # Testing
            netcat-gnu
          ];

          # Environment variables
          PKG_CONFIG_PATH = "${pkgs.openssl.dev}/lib/pkgconfig";
          OPENSSL_DIR = "${pkgs.openssl.dev}";
          OPENSSL_LIB_DIR = "${pkgs.openssl.out}/lib";
          OPENSSL_INCLUDE_DIR = "${pkgs.openssl.dev}/include";

          shellHook = ''
            echo ""
            echo "╔══════════════════════════════════════════════════════════════╗"
            echo "║           e# (ehash) Development Environment                 ║"
            echo "╚══════════════════════════════════════════════════════════════╝"
            echo ""
            
            # Add local binaries to PATH
            export PATH="$PWD/target/release:$PATH"

            # Check if binaries need to be built
            if [ ! -f "$PWD/target/release/ehash-jdc" ] || [ ! -f "$PWD/target/release/pool_sv2" ] || [ ! -f "$PWD/target/release/jd_server" ]; then
              echo "Building all binaries (first time setup, may take a few minutes)..."
              just build-all
              echo ""
            fi

            echo "Rust:     $(rustc --version)"
            echo "Bitcoin:  $(bitcoind --version 2>&1 | head -1)"
            echo ""
            echo "Ready! Run 'just dev-up' to start the dev environment."
            echo ""
          '';
        };
      }
    );
}
