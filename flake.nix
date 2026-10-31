{
  description = "oxide1090 -- a drop-in Rust replacement for the readsb ADS-B decoder";

  inputs = {
    precommit.url = "github:FredSystems/pre-commit-checks";
    nixpkgs.url = "github:nixos/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      precommit,
      nixpkgs,
      rust-overlay,
      ...
    }:
    let
      inherit (nixpkgs) lib;
      systems = lib.filter (lib.hasSuffix "-linux") precommit.lib.supportedSystems;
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
            # "fix" and corrupt.
            extraExcludes = [
              "^Documents/reference/"
              "/tests/fixtures/"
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
