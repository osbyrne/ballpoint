{
  description = "Ballpoint for Apple silicon";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    git-hooks = {
      url = "github:cachix/git-hooks.nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      nixpkgs,
      rust-overlay,
      git-hooks,
      ...
    }:
    let
      darwinSystem = "aarch64-darwin";
      darwinPkgs = nixpkgs.legacyPackages.${darwinSystem};
      release = builtins.fromJSON (builtins.readFile ./release.json);
      ballpoint = darwinPkgs.stdenvNoCC.mkDerivation {
        pname = "ballpoint";
        inherit (release) version;
        src = darwinPkgs.fetchurl {
          url = "https://github.com/osbyrne/ballpoint/releases/download/v${release.version}/Ballpoint-${release.version}-macos-arm64.dmg";
          inherit (release) sha256;
        };

        unpackPhase = ''
          ${darwinPkgs._7zz}/bin/7zz x "$src" Ballpoint.app
        '';
        # Preserve the signature on the released bundle.
        dontFixup = true;
        installPhase = ''
          test -x Ballpoint.app/Contents/MacOS/ballpoint
          mkdir -p "$out/Applications" "$out/bin"
          cp -R Ballpoint.app "$out/Applications/"
          ln -s ../Applications/Ballpoint.app/Contents/MacOS/ballpoint "$out/bin/ballpoint"
        '';
        meta.mainProgram = "ballpoint";
        meta.platforms = [ darwinSystem ];
      };

      supportedSystems = [
        "aarch64-darwin"
        "x86_64-darwin"
        "x86_64-linux"
        "aarch64-linux"
      ];

      forAllSystems =
        f:
        nixpkgs.lib.genAttrs supportedSystems (
          system:
          let
            pkgs = import nixpkgs {
              inherit system;
              overlays = [ rust-overlay.overlays.default ];
            };
            rustToolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
            preCommit = git-hooks.lib.${system}.run {
              src = ./.;
              hooks = {
                nixfmt.enable = true;
                check-merge-conflicts.enable = true;

                cargo-fmt = {
                  enable = true;
                  name = "cargo fmt";
                  entry = "${rustToolchain}/bin/cargo fmt --all -- --check";
                  files = "\\.rs$";
                  pass_filenames = false;
                };

                cargo-clippy = {
                  enable = true;
                  name = "cargo clippy";
                  entry = "${rustToolchain}/bin/cargo clippy --all-targets --locked -- -D warnings";
                  files = "\\.rs$|Cargo\\.(toml|lock)$";
                  pass_filenames = false;
                };
              };
            };
          in
          f {
            inherit
              system
              pkgs
              rustToolchain
              preCommit
              ;
          }
        );
    in
    {
      packages.${darwinSystem} = {
        default = ballpoint;
        default-bin = ballpoint;
      };

      checks = forAllSystems (
        { preCommit, ... }: {
          pre-commit-check = preCommit;
        }
      );

      devShells = forAllSystems (
        {
          pkgs,
          rustToolchain,
          preCommit,
          ...
        }:
        {
          default = pkgs.mkShell {
            packages = [
              rustToolchain
              pkgs.bun
              pkgs.oxlint
              pkgs.oxfmt
            ]
            ++ preCommit.enabledPackages;

            shellHook = preCommit.shellHook;
          };
        }
      );
    };
}
