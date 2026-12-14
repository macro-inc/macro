# starter-agent

## What it can do

| Area        | What                                                                    | Needs, beyond its Macro key         |
| ----------- | ----------------------------------------------------------------------- | ----------------------------------- |
| `calls`     | Join, place and leave Macro calls with a voice, and change that voice mid-call; post in a call's chat | nothing (speech is Macro's gateway) |
| `browser`   | Its own browser on its screen: open, read, click, type, fill a vault secret directly (`fillSecret`), paste from the clipboard, save a token a page shows to the vault (`saveToVault`), screenshot | `chromium` on the computer, `DISPLAY` |
