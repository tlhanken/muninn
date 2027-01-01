{
  description = "Muninn: plain-text memory for people and agents";

  inputs = {
    # Pinned on purpose: Bloomery changes daily. Upgrade it in its own commit.
    bloomery.url = "git+https://github.com/actionable-work/bloomery?rev=a2dd7bf0378b50682c780f5c69f0123a6fbdaafd&shallow=1";
    nixpkgs.follows = "bloomery/nixpkgs";
  };

  outputs = {
    self,
    nixpkgs,
    bloomery,
    ...
  }:
    bloomery.mkFlake {
      inherit nixpkgs;
      root = ./.;
      systems = ["x86_64-linux"];
    }
    // {
      nixosModules.default = import ./nix/hermes.nix {inherit (self) packages;};
      homeManagerModules.default = self.nixosModules.default;
      # For a Hermes without those modules, such as one in Gladsheim.
      lib.withMuninn = hermes:
        hermes.override (old: {
          extraPythonPackages =
            (old.extraPythonPackages or [])
            ++ [
              (import ./nix/hermes-plugin.nix {
                inherit (nixpkgs) lib;
                inherit (hermes) python;
              })
            ];
        });
    };
}
