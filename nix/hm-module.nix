self:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.programs.eamm-capture;
  tomlFormat = pkgs.formats.toml { };
in
{
  options.programs.eamm-capture = {
    enable = lib.mkEnableOption "Eamm Capture (Screenshot, Annotation, OCR & Screen Recording)";

    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.eamm-capture;
      description = "The eamm-capture package to install.";
    };

    settings = lib.mkOption {
      type = tomlFormat.type;
      default = { };
      description = "Settings written to ~/.config/eamm-capture/config.toml.";
    };
  };

  config = lib.mkIf cfg.enable {
    home.packages = [
      cfg.package
      pkgs.grim
      pkgs.wl-clipboard
      pkgs.wf-recorder
      pkgs.ffmpeg
      pkgs.tesseract
      pkgs.libnotify
    ];

    xdg.configFile."eamm-capture/config.toml" = lib.mkIf (cfg.settings != { }) {
      source = tomlFormat.generate "eamm-capture-config.toml" cfg.settings;
    };
  };
}
