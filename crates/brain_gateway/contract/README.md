# Refusal contract

`refusals.json` is what a runtime may rely on when a brain gateway refuses a
model call: the refusal codes (`RefusalCode`), the header naming them, and
each gateway's real out-of-credits answer, word for word.

Both ends test against it. The gateways' tests (`brain_gateway`, and
`agent_harness_service`'s Anthropic and Fireworks gateways) assert their
answer equals the body here, and the teammate runtime's tests
(`packages/teammate/behavior/agent/test/refusal.test.ts`) read every body, as
each provider's client surfaces it, back to its code. Change a refusal's
shape here and on both ends in the same change.
