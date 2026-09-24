{
  description = "e# - ehash implementation for SV2 mining with ecash integration";

  # Copy submodules (forks/mujina) into the flake source so the relative
  # `mujina` path input resolves without `?submodules=1` (Nix >= 2.27).
  inputs.self.submodules = true;

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    mujina = {
      # Relative path to the in-tree submodule so the lock is machine-independent
      # (avoids baking an absolute /home/<user>/... path into flake.lock).
      url = "path:./forks/mujina";
      flake = false;
    };
  };

  outputs = { self, nixpkgs, flake-utils, rust-overlay, mujina }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        overlays = [ (import rust-overlay) ];
        pkgs = import nixpkgs {
          inherit system overlays;
          config = {
            allowUnfree = true;
            android_sdk.accept_license = true;
          };
        };

        # Use Rust 1.91 from rust-toolchain.toml
        rustToolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;

        # Rust toolchain with Android cross-compilation target
        rustToolchainAndroid = pkgs.rust-bin.stable."1.91.0".default.override {
          extensions = [ "rustfmt" "clippy" "rust-analyzer" "rust-src" ];
          targets = [ "aarch64-linux-android" ];
        };

        # Android SDK + NDK for mobile builds
        androidComposition = pkgs.androidenv.composeAndroidPackages {
          platformVersions = [ "35" ];
          buildToolsVersions = [ "34.0.0" "35.0.0" ];
          includeNDK = true;
          ndkVersions = [ "27.2.12479018" ];
          abiVersions = [ "arm64-v8a" ];
        };
        androidSdk = androidComposition.androidsdk;
        androidNdk = "${androidSdk}/libexec/android-sdk/ndk/27.2.12479018";

        # Bitcoin Core v31.0 with native IPC/multiprocess support
        # Required by bitcoin-core-sv2 v0.3.0 (capnp Init interface methodId=3)
        # See: https://bitcoincore.org/bin/bitcoin-core-31.0/
        bitcoinCoreVersion = "31.0";
        bitcoinCoreWithIpc = let
          platformInfo = {
            "x86_64-linux" = {
              suffix = "x86_64-linux-gnu";
              hash = "sha256-0+TFijWx0Kl6RXRiyU9VUBrRZ8ZgwkXLH/pWVkHGUHQ=";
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
            # Copy only CLI/daemon binaries (skip bitcoin-qt/bitcoin-gui which need font libs)
            for f in bitcoin-${bitcoinCoreVersion}/bin/bitcoin bitcoin-${bitcoinCoreVersion}/bin/bitcoind bitcoin-${bitcoinCoreVersion}/bin/bitcoin-cli bitcoin-${bitcoinCoreVersion}/bin/bitcoin-tx bitcoin-${bitcoinCoreVersion}/bin/bitcoin-util bitcoin-${bitcoinCoreVersion}/bin/bitcoin-wallet; do
              [ -f "$f" ] && cp "$f" $out/bin/
            done
            # bitcoin-node is in libexec (IPC multiprocess binary)
            cp bitcoin-${bitcoinCoreVersion}/libexec/bitcoin-node $out/bin/
          '';

          meta = with pkgs.lib; {
            description = "Bitcoin Core v31 with native IPC/multiprocess support";
            license = licenses.mit;
            platforms = platforms.unix;
          };
        };

        # Mujina miner - open source Bitcoin mining software
        # Supports CPU mining for testing and Bitaxe hardware via USB
        # https://github.com/PioneerHash/mujina (fork of 256foundation/mujina)
        #
        # The source comes from the 'mujina' flake input, declared as the
        # relative path ./forks/mujina (the in-tree submodule) so flake.lock
        # stays machine-independent.
        #
        # After changing forks/mujina, refresh the lock hash:
        #   nix flake lock --update-input mujina
        #
        # Builds against mujina's own Cargo.lock. If the submodule is not checked
        # out the package is omitted rather than breaking evaluation.
        mujinaAvailable = builtins.pathExists "${mujina}/Cargo.lock";

        # utoipa-swagger-ui (pulled in by the mujina workspace) downloads swagger-ui
        # at build time. Pre-fetch it so the nix sandbox build succeeds.
        swaggerUiZip = pkgs.fetchurl {
          url = "https://github.com/swagger-api/swagger-ui/archive/refs/tags/v5.17.14.zip";
          hash = "sha256-SBJE0IEgl7Efuu73n3HZQrFxYX+cn5UU5jrL4T5xzNw=";
        };

        mujinaMiner = pkgs.rustPlatform.buildRustPackage rec {
          pname = "mujina-miner";
          version = "unstable-2026-09-24";

          src = mujina;

          # Stage the swagger-ui zip inside the source tree for the build script.
          postPatch = ''
            cp ${swaggerUiZip} swagger-ui.zip
          '';

          # Patch the utoipa-swagger-ui vendor build.rs to avoid fs::copy, which uses
          # copy_file_range and fails with EPERM on overlayfs mounts in the nix sandbox.
          # Replace with read+write which works regardless of filesystem.
          # The cargo vendor dir is set up by cargoSetupHook during unpackPhase, so it
          # exists by the time preBuild runs. Files are copied from the store (444), so
          # chmod before patching.
          preBuild = ''
            export SWAGGER_UI_DOWNLOAD_URL="file://$(pwd)/swagger-ui.zip"

            swagger_build_rs=$(find /build -name build.rs -path "*/utoipa-swagger-ui-9*" 2>/dev/null | head -1)
            if [ -n "$swagger_build_rs" ]; then
              chmod u+w "$swagger_build_rs"
              substituteInPlace "$swagger_build_rs" \
                --replace \
                  'fs::copy(file_path, zip_path.clone()).unwrap();' \
                  'fs::write(&zip_path, fs::read(&file_path).unwrap()).unwrap();'
              echo "Patched utoipa-swagger-ui build.rs: $swagger_build_rs"
            else
              echo "WARNING: utoipa-swagger-ui build.rs not found" >&2
            fi
          '';

          cargoLock = {
            lockFile = "${mujina}/Cargo.lock";
            allowBuiltinFetchGit = true;
          };

          nativeBuildInputs = with pkgs; [ pkg-config ];
          buildInputs = with pkgs; [ udev openssl ];

          # Only build the miner binary
          cargoBuildFlags = [ "-p" "mujina-miner" ];

          meta = with pkgs.lib; {
            description = "Open-source Bitcoin mining software";
            homepage = "https://github.com/256foundation/mujina";
            license = licenses.gpl3Plus;
            platforms = platforms.linux;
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
        # Packages - can be built with `nix build .#<name>`
        packages = pkgs.lib.optionalAttrs mujinaAvailable {
          mujina-miner = mujinaMiner;
        };

        # Android cross-compilation shell - enter with `nix develop .#android`
        devShells.android = pkgs.mkShell {
          buildInputs = with pkgs; [
            rustToolchainAndroid
            cargo-ndk
            pkg-config
            openssl
            openssl.dev
            jdk17
            gradle
            androidSdk
          ];

          ANDROID_HOME = "${androidSdk}/libexec/android-sdk";
          ANDROID_NDK_HOME = androidNdk;
          JAVA_HOME = "${pkgs.jdk17}";

          shellHook = ''
            # Write local.properties for Gradle to find the SDK/NDK
            cat > mobile/android/local.properties <<PROPS
            sdk.dir=$ANDROID_HOME
            ndk.dir=$ANDROID_NDK_HOME
            PROPS

            echo ""
            echo "╔══════════════════════════════════════════════════════════╗"
            echo "║       e# Android Build Environment (arm64)              ║"
            echo "╚══════════════════════════════════════════════════════════╝"
            echo ""
            echo "Rust:         $(rustc --version)"
            echo "Target:       aarch64-linux-android"
            echo "NDK:          $ANDROID_NDK_HOME"
            echo "Java:         $(java -version 2>&1 | head -1)"
            echo ""
            echo "Build steps:"
            echo "  ./scripts/build-android.sh   # cross-compile + generate bindings"
            echo "  cd mobile/android && ./gradlew assembleDebug"
            echo ""
          '';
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
            mprocs

            # Testing
            netcat-gnu

            # GUI runtime (Wayland + EGL/GL for hashboard)
            wayland
            libxkbcommon
            vulkan-loader
            libGL
            libglvnd

            # Android development
            android-tools

            # Lightning (for melt payouts)
            lnd
            clightning

          ]
          # Mining software (for testing)
          ++ pkgs.lib.optional mujinaAvailable mujinaMiner;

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

            # GUI runtime libraries (dlopen'd by winit/glutin at runtime)
            export LD_LIBRARY_PATH="${pkgs.lib.makeLibraryPath [
              pkgs.wayland
              pkgs.libxkbcommon
              pkgs.vulkan-loader
              pkgs.libGL
              pkgs.libglvnd
            ]}''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"

            # Check if binaries need to be built
            if [ ! -f "$PWD/target/release/ehash-jdc" ] || [ ! -f "$PWD/target/release/pool_sv2" ] || [ ! -f "$PWD/target/release/jd_server" ]; then
              echo "Building all binaries (first time setup, may take a few minutes)..."
              just build-all
              echo ""
            fi

            echo "Rust:     $(rustc --version)"
            echo "Bitcoin:  $(bitcoind --version 2>&1 | head -1)"
            echo "LND:      $(lnd --version 2>&1 | head -1)"
            echo "CLN:      $(lightningd --version 2>&1 | head -1)"
            echo "mprocs:   $(mprocs --version)"
            echo "mujina:   $(which mujina-minerd >/dev/null 2>&1 && echo 'available' || echo 'not found')"
            echo "ehash:    $(which ehash >/dev/null 2>&1 && echo 'available' || echo 'run: just build')"
            echo ""
            echo "Commands:"
            echo "  just dev       - Start dev environment with TUI (recommended)"
            echo "  just dev-up    - Start dev environment (no TUI)"
            echo "  just dev-fund  - Generate regtest blocks"
            echo ""
            echo "After 'just dev', use ehash-cli with:"
            echo "  ehash --wallet-path .ehash-dev/wallet.json wallet show"
            echo "  ehash --wallet-path .ehash-dev/wallet.json quotes list --mint http://127.0.0.1:<port>"
            echo ""
          '';
        };
      }
    );
}
