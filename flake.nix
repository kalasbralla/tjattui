{
  description = "tjattui: a ratatui client for the WeeChat relay";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

    # Only for checks.<system>.home-module.
    home-manager = {
      url = "github:nix-community/home-manager/master";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      home-manager,
    }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      packages = forAllSystems (pkgs: {
        default = pkgs.callPackage ./package.nix { };

        # A first look: a WeeChat with a made-up chat, and tjattui on it.
        demo = pkgs.writeShellApplication {
          name = "tjattui-demo";
          runtimeInputs = [
            pkgs.weechat
            self.packages.${pkgs.stdenv.hostPlatform.system}.default
          ];
          text = ''
            dir=$(mktemp -d)
            export TJT_DEMO_SHELL=1 TJT_DEMO_PORT=$((RANDOM % 10000 + 20000))
            bash ${./scripts}/demo.sh >"$dir/log" &
            demo=$!
            trap 'kill "$demo" 2>/dev/null || true; wait "$demo" || true; rm -rf "$dir"' EXIT
            echo "starting a WeeChat with a made-up chat"
            until grep -q TJATTUI_URL "$dir/log"; do sleep 0.1; done
            XDG_CONFIG_HOME=$dir/config XDG_STATE_HOME=$dir/state XDG_CACHE_HOME=$dir/cache \
              TJATTUI_URL=tcp://127.0.0.1:$TJT_DEMO_PORT TJATTUI_PASSWORD=demo tjattui
          '';
        };
      });

      homeModules.default = import ./nix/home-module.nix { inherit self; };

      # `nix flake check` is the gate. CI runs the same command.
      checks = forAllSystems (
        pkgs:
        let
          tjattui = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
        in
        {
          # The build runs the unit tests.
          package = tjattui;

          # The build runs shellcheck.
          demo = self.packages.${pkgs.stdenv.hostPlatform.system}.demo;

          clippy = tjattui.overrideAttrs (old: {
            pname = "tjattui-clippy";
            nativeBuildInputs = old.nativeBuildInputs ++ [ pkgs.clippy ];
            buildPhase = "cargo clippy --offline --all-targets -- -D warnings";
            doCheck = false;
            installPhase = "touch $out";
            dontFixup = true;
          });

          format =
            pkgs.runCommand "tjattui-format"
              {
                nativeBuildInputs = with pkgs; [
                  cargo
                  rustfmt
                  nixfmt
                  shellcheck
                ];
              }
              ''
                export HOME=$TMPDIR
                (cd ${tjattui.src} && cargo fmt --check)
                nixfmt --check ${./flake.nix} ${./package.nix} ${./nix/home-module.nix}
                shellcheck ${./scripts}/*.sh ${./tests}/*.sh
                touch $out
              '';

          # The package against a real IRC server and a real WeeChat.
          e2e =
            pkgs.runCommand "tjattui-e2e"
              {
                nativeBuildInputs = with pkgs; [
                  tjattui
                  ngircd
                  ergochat
                  weechat
                  openssl
                  tmux
                ];
              }
              ''
                # The sandbox has no system certificates, which the preview downloads load.
                export SSL_CERT_FILE=${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt
                bash ${./tests/e2e.sh}
                touch $out
              '';

          home-module =
            (home-manager.lib.homeManagerConfiguration {
              inherit pkgs;
              modules = [
                self.homeModules.default
                {
                  home.username = "check";
                  home.homeDirectory = "/home/check";
                  home.stateVersion = "26.05";
                  programs.tjattui = {
                    enable = true;
                    settings = {
                      url = "tcp://127.0.0.1:9000";
                      password_command = "echo check";
                      ui.style = "classic";
                    };
                  };
                }
              ];
            }).activationPackage;
        }
      );

      # nix fmt gives a directory, but nixfmt takes only files.
      formatter = forAllSystems (
        pkgs:
        pkgs.writeShellApplication {
          name = "fmt";
          runtimeInputs = [ pkgs.nixfmt ];
          text = ''find "''${1:-.}" -name '*.nix' -exec nixfmt {} +'';
        }
      );

      devShells = forAllSystems (pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [
            cargo
            rustc
            clippy
            rustfmt
            rust-analyzer
            cargo-audit
          ];
        };
      });
    };
}
