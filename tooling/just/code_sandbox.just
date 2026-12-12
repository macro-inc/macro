# code_execution_service's real sandbox tests (bwrap, user namespaces,
# seccomp, Landlock, cgroup limits, escape probes) in a privileged container
# under the service's entrypoint. Arguments go to the test binary.
code-sandbox-test *args:
    services/code_execution_service/tests/run-in-container.sh {{args}}
