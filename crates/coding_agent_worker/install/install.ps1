# macrod's installer is published with each release as macrod-install.ps1.
# This copy only forwards there, so the command published before the move
#
#   irm https://raw.githubusercontent.com/macro-inc/macro/main/crates/coding_agent_worker/install/install.ps1 | iex
#
# keeps working.
irm https://github.com/macro-inc/macro/releases/latest/download/macrod-install.ps1 | iex
