{
  lib,
  stdenv,
  rustPlatform,
  rustc,
  cargo,
  cmake,
  ninja,
  pkg-config,
  qt6,
}:

stdenv.mkDerivation (finalAttrs: {
  pname = "eamm-capture";
  version = "0.1.0";

  src = lib.cleanSourceWith {
    src = ../.;
    filter =
      path: _type:
      let
        base = baseNameOf path;
      in
      !(lib.elem base [
        "target"
        "build"
        "result"
        ".git"
        ".direnv"
      ]);
  };

  cargoDeps = rustPlatform.importCargoLock {
    lockFile = ../Cargo.lock;
  };

  nativeBuildInputs = [
    cargo
    rustc
    rustPlatform.cargoSetupHook
    cmake
    ninja
    pkg-config
    qt6.wrapQtAppsHook
  ];

  buildInputs = [
    qt6.qtbase
    qt6.qtdeclarative
    qt6.qtimageformats
    qt6.qtwayland
  ];

  dontUseCmakeConfigure = true;

  buildPhase = ''
    runHook preBuild

    cargo build --release --frozen -p capture-ffi

    cmake -S ui -B build -G Ninja \
      -DCMAKE_BUILD_TYPE=Release \
      -DCMAKE_INSTALL_PREFIX=$out \
      -DCAPTURE_CORE_LIB=$PWD/target/release/libcapture_core.a \
      -DCAPTURE_FFI_INCLUDE=$PWD/crates/capture-ffi/include

    cmake --build build -j $NIX_BUILD_CORES

    runHook postBuild
  '';

  installPhase = ''
    runHook preInstall

    cmake --install build

    runHook postInstall
  '';

  meta = with lib; {
    description = "Eamm Capture — Native Rust + Qt6/QML screenshot, annotation, OCR & screen recording suite";
    license = with licenses; [
      mit
      asl20
    ];
    platforms = platforms.linux;
    mainProgram = "eamm-capture";
  };
})
