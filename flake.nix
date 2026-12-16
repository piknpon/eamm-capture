{
  description = "eamm-capture — Native Rust + Qt6/QML screenshot, annotation, OCR & recording suite for Eamm Shell";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";
  };

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      packages = forAllSystems (
        pkgs:
        let
          eamm-capture = pkgs.callPackage ./nix/package.nix { };
        in
        {
          default = eamm-capture;
          inherit eamm-capture;
        }
      );

      overlays.default = final: _prev: {
        eamm-capture = final.callPackage ./nix/package.nix { };
      };

      homeManagerModules.default = import ./nix/hm-module.nix self;

      devShells = forAllSystems (
        pkgs:
        {
          default = pkgs.mkShell {
            packages = with pkgs; [
              cargo
              rustc
              rustfmt
              clippy
              rust-analyzer
              cmake
              ninja
              pkg-config
              gcc
              grim
              wl-clipboard
              qt6.qtbase
              qt6.qtdeclarative
              qt6.qtimageformats
              qt6.qtwayland
              qt6.qttools
            ];

            shellHook = ''
              export QML2_IMPORT_PATH="${pkgs.qt6.qtdeclarative}/lib/qt-6/qml''${QML2_IMPORT_PATH:+:$QML2_IMPORT_PATH}"
              export QT_PLUGIN_PATH="${pkgs.qt6.qtbase}/lib/qt-6/plugins:${pkgs.qt6.qtimageformats}/lib/qt-6/plugins:${pkgs.qt6.qtwayland}/lib/qt-6/plugins''${QT_PLUGIN_PATH:+:$QT_PLUGIN_PATH}"
            '';
          };
        }
      );
    };
}
