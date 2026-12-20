{
  lib,
  rustPlatform,
  makeWrapper,
  ffmpeg-headless,
  yt-dlp,
  magic-wormhole-rs,
}:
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

  nativeBuildInputs = [ makeWrapper ];

  # Video cards and inline playback run ffmpeg, ffprobe and yt-dlp, file transfers wormhole-rs.
  # mpv (sound, M-v then m) comes from the PATH of the user. --suffix keeps the tools of the user
  # first.
  postInstall = ''
    wrapProgram $out/bin/tjattui --suffix PATH : ${
      lib.makeBinPath [
        ffmpeg-headless
        yt-dlp
        magic-wormhole-rs
      ]
    }
  '';

  meta = {
    description = "A ratatui client for the WeeChat relay";
    mainProgram = "tjattui";
    platforms = lib.platforms.linux;
  };
}
