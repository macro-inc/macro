{ pkgs, ... }:
{
  home.stateVersion = "26.11";
  home.packages = [ pkgs.jq ];
}
