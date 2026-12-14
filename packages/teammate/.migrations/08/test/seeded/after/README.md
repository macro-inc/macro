# starter-agent

## What it can do

| Area        | What                                                                    | Needs, beyond its Macro key         |
| ----------- | ----------------------------------------------------------------------- | ----------------------------------- |
| `secrets`   | The team's vault: search, fill into browser fields (`fillSecret`) or copy a field or TOTP code to the clipboard, create and update, request access (with live wakes); never a value | `enable-agent-teammates` and `enable-passwords-v1` for the agent's creator; `xclip` and `timeout` on the computer |
| `browser`   | Its own browser on its screen: open, read, click, type, fill a vault secret directly (`fillSecret`), paste from the clipboard, save a token a page shows to the vault (`saveToVault`), screenshot | `chromium` on the computer, `DISPLAY` |
