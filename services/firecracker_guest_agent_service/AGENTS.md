# firecracker_guest_agent

The root daemon inside a Firecracker Macro computer that runs programs for the
host agent (`services/firecracker_host_service`) over vsock port 1024, the
role `incus exec` plays for Incus guests. Protocol: `firecracker_host_api::exec`.

## Gotchas

- Only the host can open a guest's vsock, so there is no authentication: the
  host agent is the only peer. Never expose it on a network socket.
- The program's environment is exactly the request's; nothing is inherited.
