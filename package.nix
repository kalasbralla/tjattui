{
  lib,
  rustPlatform,
  makeWrapper,
  cacert,
  ffmpeg-headless,
  yt-dlp,
}:
rustPlatform.buildRustPackage {
  pname = "tjattui";
  version = (lib.importTOML ./Cargo.toml).package.version;

  src = lib.fileset.toSource {
    root = ./.;
    fileset = lib.fileset.unions [
      ./Cargo.toml
      ./Cargo.lock
      ./config.example.toml
      ./src
    ];
  };

  cargoLock.lockFile = ./Cargo.lock;

  nativeBuildInputs = [ makeWrapper ];

  # The tests start the HTTP client of the previews, which needs CA certificates.
  preCheck = ''
    export SSL_CERT_FILE=${cacert}/etc/ssl/certs/ca-bundle.crt
  '';

  # Video cards and inline playback run ffmpeg, ffprobe and yt-dlp. mpv (sound, M-v then m)
  # comes from the PATH of the user. --suffix keeps the tools of the user first.
  postInstall = ''
    wrapProgram $out/bin/tjattui --suffix PATH : ${
      lib.makeBinPath [
        ffmpeg-headless
        yt-dlp
      ]
    }
  '';

  meta = {
    description = "A ratatui client for the WeeChat relay";
    license = lib.licenses.mit;
    mainProgram = "tjattui";
    platforms = lib.platforms.linux;
  };
}
