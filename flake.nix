{
  description = "oxide1090 -- a drop-in Rust replacement for the readsb ADS-B decoder";

  inputs = {
    precommit.url = "github:FredSystems/pre-commit-checks";
    nixpkgs.url = "github:nixos/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    # Parity baseline for the differential test harness (01.13+). Pinned to
    # the exact commit this repo is being built against; bumping it is a
    # deliberate PR, never an automerge (see renovate.json).
    readsb-src = {
      url = "github:wiedehopf/readsb/6a8287d7ad275fd3663918c74e6a7c2765b06a7e";
      flake = false;
    };
  };

  outputs =
    {
      self,
      precommit,
      nixpkgs,
      rust-overlay,
      readsb-src,
      ...
    }:
    let
      inherit (nixpkgs) lib;
      systems = lib.filter (lib.hasSuffix "-linux") precommit.lib.supportedSystems;

      # Builds the upstream C readsb reference binary from readsb-src, using
      # its default feature set (no SDR backends -- see PLAN_01_FOUNDATION.md
      # 01.12). Shared between `packages.<system>.readsb-reference` and the
      # dev shells' OXIDE1090_READSB_REFERENCE export.
      mkReadsbReference =
        pkgs:
        pkgs.stdenv.mkDerivation {
          pname = "readsb-reference";
          version = "3.16.20-6a8287d";
          src = readsb-src;

          nativeBuildInputs = [ pkgs.pkg-config ];
          buildInputs = [
            pkgs.zstd
            pkgs.zlib
            pkgs.ncurses
          ];

          # readsb's Makefile computes READSB_VERSION with `:=` by shelling
          # out to `git show`/`git describe`/`date`, none of which are
          # reproducible (or even available) in the Nix sandbox. Override it
          # on the command line with the exact string the parity commit
          # carries. Two things make this fiddly:
          #
          # 1. The value contains spaces ("wiedehopf git: 6a8287d"), so it
          #    cannot go through the plain `makeFlags` attribute: when
          #    nixpkgs' genericBuild sees an env var that isn't already a
          #    bash array, concatTo() falls back to unquoted expansion, and
          #    bash's default word-splitting would chop "git:" and
          #    "6a8287d" into separate make targets ("No rule to make
          #    target 'wiedehopf'"). Building makeFlagsArray by hand in
          #    preBuild keeps each flag one exact argv word (confirmed
          #    against nixpkgs' setup.sh concatTo()).
          # 2. The Makefile's own default assignment is
          #    `READSB_VERSION := "$(shell ...)"` -- note the literal
          #    double quotes wrapped *around* the shell call, which become
          #    part of the variable's value. Those embedded quotes matter:
          #    CFLAGS later does `-DMODES_READSB_VERSION=\"$(READSB_VERSION)\"`,
          #    and when make's recipe line is handed to /bin/sh, the
          #    sequence `\""<value>"\"` is what shell-quotes the spaces in
          #    <value> into one token. Overriding READSB_VERSION without
          #    those embedded quotes reintroduces the word-splitting bug
          #    one level down, inside the compiler recipe. So the override
          #    must carry its own literal quotes too, matching the
          #    Makefile's own convention exactly.
          preBuild = ''
            makeFlagsArray+=(
              'READSB_VERSION="3.16.20 wiedehopf git: 6a8287d"'
              "OPTIMIZE=-g"
              "DISABLE_INTERACTIVE=no"
            )
          '';

          # OPTIMIZE=-g above keeps -g in CFLAGS; dontStrip keeps fixupPhase
          # from stripping it back out. Full DWARF is required for 01.14's
          # pahole struct-layout dumps.
          dontStrip = true;

          installPhase = ''
            install -Dm755 readsb $out/bin/readsb
            ln -s readsb $out/bin/viewadsb
          '';

          meta = {
            description = "Upstream wiedehopf/readsb C build -- the parity baseline for oxide1090's differential tests";
            homepage = "https://github.com/wiedehopf/readsb";
            license = lib.licenses.gpl3Plus;
            mainProgram = "readsb";
            platforms = lib.platforms.linux;
          };
        };

      # Builds the C oracle harness programs (harness/*.c, see
      # harness/README.md) against the same readsb objects as the reference.
      # harness/Makefile does the work: it runs readsb's own Makefile with the
      # overrides mkReadsbReference uses (so the READSB_VERSION quoting
      # explained there applies here too, and is handled in the Makefile), then
      # compiles every harness/*.c. Adding a program adds a .c file; this
      # derivation does not change. Exposed as `packages.<system>.readsb-harness`
      # and through OXIDE1090_READSB_HARNESS in the dev shells.
      mkReadsbHarness =
        pkgs:
        pkgs.stdenv.mkDerivation {
          pname = "readsb-harness";
          version = "3.16.20-6a8287d";
          src = ./harness;

          nativeBuildInputs = [ pkgs.pkg-config ];
          buildInputs = [
            pkgs.zstd
            pkgs.zlib
            pkgs.ncurses
          ];

          READSB_SRC = readsb-src;

          # The harness objects keep readsb's -g, as in the reference build.
          dontStrip = true;

          meta = {
            description = "C oracle programs for oxide1090's differential tests, built from the upstream readsb objects";
            homepage = "https://github.com/wiedehopf/readsb";
            license = lib.licenses.gpl3Plus;
            platforms = lib.platforms.linux;
          };
        };
    in
    {
      ##########################################################################
      ## CHECKS — base + rust, merged by hand so the tombi hook can be added
      ##########################################################################
      checks = builtins.listToAttrs (
        map (
          system:
          let
            pkgs = import nixpkgs { inherit system; };

            # git-hooks.nix, reached transitively through the shared precommit
            # flake. Used to re-run the hook generation with our extra TOML
            # hook merged in (mkCheck has no extraHooks parameter, so we
            # reconstruct the merged hook set the same way mkCheck does).
            gitHooks = precommit.inputs.git-hooks;

            # Binary test fixtures (e.g. TZif files) contain bytes that the
            # text hooks (mixed-line-ending, trailing-whitespace) would
            # "fix" and corrupt. harness/config_fields.inc is C source, but
            # prettier infers the HTML parser from the .inc extension and
            # reflows its comments and one-per-line entries into prose.
            extraExcludes = [
              "^Documents/reference/"
              "/tests/fixtures/"
              "^harness/config_fields\\.inc$"
            ];

            # The shared base + rust modules, exactly as mkCheck would build
            # them. We merge their hooks/excludes/passthru ourselves so we can
            # add the tombi hook before handing the result to git-hooks.
            baseModule = precommit.lib.mkBaseCheck { inherit system extraExcludes; };
            rustModule = precommit.lib.mkRustCheck {
              inherit system extraExcludes;
              enableXtask = true;
              xtaskType = "pc";
            };

            # Custom hook: lint every staged TOML file with tombi, failing the
            # commit on warnings as well as errors.
            tombiHook = {
              tombi = {
                enable = true;
                name = "tombi (TOML lint)";
                description = "Lint TOML files with tombi, failing on warnings.";
                entry = "${pkgs.tombi}/bin/tombi lint --error-on-warnings";
                files = "\\.toml$";
                language = "system";
                pass_filenames = true;
              };
            };

            mergedHooks = baseModule.hooks // rustModule.hooks // tombiHook;
            mergedExcludes = (baseModule.excludes or [ ]) ++ (rustModule.excludes or [ ]) ++ extraExcludes;

            run = gitHooks.lib.${system}.run {
              src = ./.;
              hooks = mergedHooks;
              excludes = mergedExcludes;
            };
          in
          {
            name = system;
            value = {
              pre-commit-check = run // {
                passthru = {
                  devPackages = (baseModule.passthru.devPackages or [ ]) ++ (rustModule.passthru.devPackages or [ ]);
                  libPath = (baseModule.passthru.libPath or [ ]) ++ (rustModule.passthru.libPath or [ ]);
                };
                shellHook = run.shellHook or "";
                enabledPackages = run.enabledPackages or [ ];
              };
            };
          }
        ) systems
      );

      ##########################################################################
      ## PACKAGES — the upstream C readsb reference build (01.12) and the C
      ## oracle harness programs built from the same sources (02.2).
      ##########################################################################
      packages = builtins.listToAttrs (
        map (system: {
          name = system;
          value =
            let
              pkgs = import nixpkgs { inherit system; };
            in
            {
              readsb-reference = mkReadsbReference pkgs;
              readsb-harness = mkReadsbHarness pkgs;
            };
        }) systems
      );

      ##########################################################################
      ## DEV SHELLS — `default` (interactive) and `ci` (lean) via a shared
      ## builder. Both carry the toolchain pinned by rust-toolchain.toml.
      ##########################################################################
      devShells = builtins.listToAttrs (
        map (system: {
          name = system;

          value =
            let
              pkgs = import nixpkgs {
                inherit system;
                overlays = [ rust-overlay.overlays.default ];
              };

              toolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;

              # nixpkgs' cargo-llvm-cov derivation runs its own integration
              # test suite in checkPhase, which spawns `cargo test` against
              # fixture crates under `llvm-cov-target`. On this nixos-unstable
              # revision that inner test binary SIGSEGVs for most fixtures --
              # a known LLVM/rustc/cargo-llvm-cov version-skew issue tracked
              # upstream (NixOS/nixpkgs#468654, #467882, #354058; nixpkgs'
              # own package.nix documents the same failure mode). The built
              # `cargo-llvm-cov` binary itself works fine; only its own test
              # suite is affected. Skip checks rather than block the dev
              # shell on an upstream packaging issue. Safe to drop once
              # nixpkgs picks up a fix.
              cargoLlvmCov = pkgs.cargo-llvm-cov.overrideAttrs (_old: {
                doCheck = false;
              });

              # Unified check result (base + rust), for its shellHook and
              # enabledPackages.
              chk = self.checks.${system}.pre-commit-check;

              # The C readsb reference build (01.12), shared by both shells
              # via OXIDE1090_READSB_REFERENCE for the 01.13 difftest harness.
              readsbReference = self.packages.${system}.readsb-reference;

              # The C oracle harness programs (02.2), shared by both shells
              # via OXIDE1090_READSB_HARNESS (a directory of programs).
              readsbHarness = self.packages.${system}.readsb-harness;

              corePkgs = chk.enabledPackages or [ ];

              # Tooling shared by `ci` and `default`: the pinned toolchain,
              # the xtask-invoked tools, and the approved libzstd exception
              # (zstd library + headers, for 01.11's pahole/pkg-config work).
              ciTools = [
                toolchain
                pkgs.cargo-nextest
                pkgs.cargo-deny
                pkgs.cargo-machete
                pkgs.tombi
                pkgs.typos
                pkgs.markdownlint-cli2
                pkgs.pkg-config
                pkgs.zstd.dev
                pkgs.pahole
              ];

              # Interactive-only extras: rust-analyzer (from nixpkgs, since
              # rust-toolchain.toml intentionally omits the rust-analyzer
              # component -- see rust-toolchain.toml's comment) and
              # cargo-llvm-cov for local coverage runs.
              devOnlyTools = [
                pkgs.rust-analyzer
                cargoLlvmCov
              ];

              mkOxide1090Shell =
                extraTools:
                pkgs.mkShell {
                  # ciTools (which starts with the pinned `toolchain`) must come
                  # before corePkgs: mkShell's PATH lists earlier buildInputs
                  # first, and corePkgs carries the pre-commit module's own
                  # nixpkgs-provided cargo/clippy, which would otherwise shadow
                  # the pinned toolchain and break version-sensitive clippy
                  # runs (rust-toolchain.toml pins a newer rustc than nixpkgs).
                  buildInputs = ciTools ++ corePkgs ++ extraTools;

                  shellHook = ''
                    ${chk.shellHook}

                    # Belt-and-suspenders: force the pinned toolchain back to
                    # the front of PATH in case chk.shellHook (or anything it
                    # sources) re-prepends corePkgs' own cargo/clippy.
                    export PATH="${toolchain}/bin:$PATH"

                    export OXIDE1090_READSB_REFERENCE="${readsbReference}/bin/readsb"
                    export OXIDE1090_READSB_HARNESS="${readsbHarness}/bin"

                    alias pre-commit="pre-commit run --all-files"
                  '';
                };
            in
            {
              default = mkOxide1090Shell devOnlyTools;
              ci = mkOxide1090Shell [ ];
            };
        }) systems
      );

      ##########################################################################
      ## FORMATTER — `nix fmt`
      ##########################################################################
      formatter = builtins.listToAttrs (
        map (system: {
          name = system;
          value = (import nixpkgs { inherit system; }).nixfmt;
        }) systems
      );
    };
}
