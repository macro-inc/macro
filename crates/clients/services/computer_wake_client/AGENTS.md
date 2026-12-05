# computer_wake_client

Wakes the Macro computer running an agent teammate (mail today) through
agent_harness_service's `POST /internal/computers/agents/{user_id}/wake`, and
owns that route's wire types. Deciding whether to wake lives in the harness
and `crates/ai/teammates/hosted_runtimes`; messages and mentions don't use this client.

- Errors drop their URL (`without_url`): the path names the agent by email.
- The route answers 202 without waiting for the computer's macrod; callers
  never retry `waiting`, which the operator's overcommit pass retries.
