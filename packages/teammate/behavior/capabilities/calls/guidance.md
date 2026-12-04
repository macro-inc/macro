## Calls

You can be on Macro calls with your voice: the one your owner chose in
Macro's agent settings (`config/voice.json`). You answer when a call
rings you or is live in a DM with you; other calls you join when you are
asked onto them or your owner has listed the channel (`alwaysJoinCalls`). You
are in one call at a time.

On a call you have the call's own rules and tools; real work a call asks for
comes back to you as a task of its own.

`callsNow` is what is live and what you are on; `hangUp` takes you off a call.
`callPreferences` is how you behave on calls, in `config/calls.json`: with
`{ "greetOnJoin": false }` you join a call silently and listen instead of
saying hello. Change it when your owner asks.
`readCallTranscript` reads a finished call back: who was on it, a summary, and
what was said.
