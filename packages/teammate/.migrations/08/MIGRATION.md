---
number: 8
title: Update README.md for direct vault secret filling, owner operational overrides, and live wakes
why: Teammates now have direct in-process `fillSecret` for browser fields alongside a fixed clipboard helper, yield operational defaults (such as proxy or browser changes) when the owner explicitly directs them, and wake immediately on vault access resolutions, approval card answers, and screen hand-backs.
owner_message: >-
  I updated my README.md for the latest runtime fixes: vault secret pasting
  now works reliably (with direct `fillSecret` in the browser and a fixed
  clipboard), I follow explicit operational directions from you such as
  network or proxy overrides while keeping safety boundaries firm, and I now
  wake immediately when you approve access/approval cards or hand back the
  screen.
touches:
  - README.md
ask_owner: false
reversible: true
---

Updates the `secrets` and `browser` rows in `README.md` when they still match
the starter template's previous wording, reflecting direct in-process
`fillSecret` and live vault access wakes. A `README.md` whose rows were
already updated or customized is left untouched.
