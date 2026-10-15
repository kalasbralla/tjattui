{ lib, rustPlatform }:
rustPlatform.buildRustPackage {
  pname = "tjattui";
  version = "0.1.0";

  src = lib.fileset.toSource {
    root = ./.;
    fileset = lib.fileset.unions [
      ./Cargo.toml
      ./Cargo.lock
      ./src
    ];
  };

  cargoLock.lockFile = ./Cargo.lock;

  meta = {
    description = "A ratatui client for the WeeChat relay";
    mainProgram = "tjattui";
    platforms = lib.platforms.linux;
  };
}
