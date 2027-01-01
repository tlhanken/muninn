# Makes Muninn the memory of Hermes. The same module serves NixOS and Home Manager,
# because the options of Hermes have the same names in both.
{packages}: {
  config,
  lib,
  pkgs,
  ...
}: let
  plugin = import ./hermes-plugin.nix {
    inherit (pkgs) lib;
    inherit (config.services.hermes-agent.package) python;
    settings = (pkgs.formats.json {}).generate "muninn.json" config.services.muninn-hermes.settings;
  };
in {
  options.services.muninn-hermes.settings = lib.mkOption {
    description = ''
      What integrations/hermes/README.md lists for muninn.json. It lands in the Nix
      store, which everybody on this computer can read, so no keys belong here.
    '';
    example = {
      home = "~/muninn";
      owner = "p_robin";
      clearance = "private";
    };
    type = lib.types.submodule {
      freeformType = (pkgs.formats.json {}).type;
      options = {
        command = lib.mkOption {
          type = lib.types.str;
          default = lib.getExe' packages.${pkgs.stdenv.hostPlatform.system}.muninn "muninn";
          defaultText = "the muninn of this flake";
          description = "The program `muninn`.";
        };
        home = lib.mkOption {
          type = lib.types.str;
          description = "Muninn's folder, made with `muninn init`. Hermes must be able to write there.";
        };
        owner = lib.mkOption {
          type = lib.types.str;
          description = "The Muninn ID of whoever types on the command line.";
        };
      };
    };
  };

  config.services.hermes-agent = {
    extraPythonPackages = [plugin];
    # Without `mkDefault`, which Hermes would write into its settings as it stands.
    settings.memory.provider = "muninn";
  };
}
