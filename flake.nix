{
  description = "Ballpoint for Apple silicon";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";

  outputs = { nixpkgs, ... }:
    let
      system = "aarch64-darwin";
      pkgs = nixpkgs.legacyPackages.${system};
      release = builtins.fromJSON (builtins.readFile ./release.json);
      ballpoint = pkgs.stdenvNoCC.mkDerivation {
        pname = "ballpoint";
        inherit (release) version;
        src = pkgs.fetchurl {
          url = "https://github.com/osbyrne/ballpoint/releases/download/v${release.version}/Ballpoint-${release.version}-macos-arm64.dmg";
          inherit (release) sha256;
        };

        unpackPhase = ''
          ${pkgs._7zz}/bin/7zz x "$src" Ballpoint.app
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
        meta.platforms = [ system ];
      };
    in {
      packages.${system} = {
        default = ballpoint;
        default-bin = ballpoint;
      };
    };
}
