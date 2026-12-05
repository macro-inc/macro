# The everyday command-line tools on every Macro computer: the image installs
# them system-wide (people's computers and macrod's sessions use them), and
# macro-base gives a teammate the same list as `macro.base.packages`, which
# it can trim or extend.
pkgs:
with pkgs;
[
  nodejs_24
  python3
  uv
  gcc
  gnumake
  pkg-config
  openssl
  curl
  wget
  jq
  unzip
  zip
  xz
  zstd
  file
  tmux
  rsync
  htop
  lsof
  psmisc
  vim
]
