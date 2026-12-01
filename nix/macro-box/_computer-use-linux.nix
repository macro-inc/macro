# computer-use-linux (MIT), the agent's desktop control MCP server, built from
# source at a pinned release. On the agent's X11 display it screenshots with a
# root-window GetImage, types and clicks through xdotool/XTEST, lists windows
# through wmctrl and xprop, and reads AT-SPI trees on the session bus.
{ pkgs }:
let
  inherit (pkgs) lib;
in
pkgs.rustPlatform.buildRustPackage (finalAttrs: {
  pname = "computer-use-linux";
  version = "0.7.66";
  src = pkgs.fetchFromGitHub {
    owner = "agent-sh";
    repo = "computer-use-linux";
    tag = "v${finalAttrs.version}";
    hash = "sha256-mwcG1HUc7oSARZMMfdsIJr8dlhs265u/ll+L7z4WzKo=";
  };
  cargoHash = "sha256-HPWHILI2uusVgrAcPRWxmM5QJ+QLLuX+/VfmHRYoTMY=";
  nativeBuildInputs = [ pkgs.makeWrapper ];
  # Its tests drive a live desktop session and compositor.
  doCheck = false;
  # Programs it runs by name. (libxkbcommon was for its dlopen up to 0.7.49;
  # 0.7.66 parses keymaps itself, so that prefix is harmless and can go.)
  postInstall = ''
    for program in $out/bin/*; do
      wrapProgram "$program" \
        --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath [ pkgs.libxkbcommon ]} \
        --prefix PATH : ${
          lib.makeBinPath [
            pkgs.xdotool
            pkgs.wmctrl
            pkgs.xprop
            pkgs.xrandr
            pkgs.glib
            pkgs.dbus
            pkgs.procps
            pkgs.fontconfig
            pkgs.xdg-user-dirs
          ]
        }
    done
  '';
  meta = {
    description = "Linux desktop control over MCP: AT-SPI trees, screenshots and input";
    homepage = "https://github.com/agent-sh/computer-use-linux";
    license = lib.licenses.mit;
    mainProgram = "computer-use-linux";
    platforms = lib.platforms.linux;
  };
})
