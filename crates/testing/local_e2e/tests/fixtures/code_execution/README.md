# Code execution escape probes

Adapted from the code-mode security audit's lab programs (`fs`, `net`, `run`,
`dos`) for the public MCP's `ExecuteCode`: each runs as a real program in the
code execution service's bubblewrap sandbox (`../../code_execution_sandbox.rs`).

Every program returns `{data: {probes, info}}`. Each `probes` entry is an
attempt to escape (read outside the run directory, reach the network past
the SDK forwarder, start a process, load native code) and must end `ERR: ...`.
`info` holds what a reader of the results wants to see but that is not an
escape (the working directory, whether `localStorage` works on scratch).

Dynamic imports go through `load()` so `deno check` doesn't try to resolve
their targets before the program runs.
