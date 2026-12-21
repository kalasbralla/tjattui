{ self }:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.programs.tjattui;
  toml = pkgs.formats.toml { };
in
{
  options.programs.tjattui = {
    enable = lib.mkEnableOption "tjattui, a terminal client for the WeeChat relay";

    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      defaultText = lib.literalExpression "tjattui.packages.\${system}.default";
      description = "The tjattui package to install.";
    };

    settings = lib.mkOption {
      type = toml.type;
      default = { };
      example = lib.literalExpression ''
        {
          url = "wss://weechat.example.org/weechat";
          password_command = "cat /run/secrets/weechat-relay";
          ui.style = "classic";
        }
      '';
      description = ''
        The content of `config.toml`, with the keys of `config.example.toml`. When it is
        empty, no file is made, and `tjattui setup` writes one. The file is in the Nix store,
        which each user can read, so do not put a password in it. Use `password_command`.
      '';
    };
  };

  config = lib.mkIf cfg.enable {
    home.packages = [ cfg.package ];
    xdg.configFile."tjattui/config.toml" = lib.mkIf (cfg.settings != { }) {
      source = toml.generate "tjattui-config.toml" cfg.settings;
    };
  };
}
