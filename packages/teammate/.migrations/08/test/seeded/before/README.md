# starter-agent

## What it can do

| Area        | What                                                                    | Needs, beyond its Macro key         |
| ----------- | ----------------------------------------------------------------------- | ----------------------------------- |
| `secrets`   | The team's vault: search, copy a field or TOTP code to the clipboard, create and update, request access; never a value | `enable-agent-teammates` and `enable-passwords-v1` for the agent's creator; `xclip` and `timeout` on the computer |
| `browser`   | Its own browser on its screen: open, read, click, type, paste a vault secret into a login form, save a token a page shows to the vault (`saveToVault`), screenshot | `chromium` on the computer, `DISPLAY` |
