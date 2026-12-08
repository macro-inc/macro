# computer_wake_client

Wakes the Macro computer running an agent teammate through
agent_harness_service's `POST /internal/computers/agents/{user_id}/wake`, and
owns that route's wire types (`WakeCause`, also used inside the harness).
Deciding whether to wake lives in the harness and `crates/ai/teammates/hosted_runtimes`.
No service calls it since mail moved onto `crates/ai/teammates/teammate_events`, and
messages and mentions never did; it goes with the route once they move. New
wakes for an event go through `teammate_events`, never here.

- Errors drop their URL (`without_url`): the path names the agent by email.
- The route answers 202 without waiting for the computer's macrod; callers
  never retry `waiting`, which the operator's overcommit pass retries.
