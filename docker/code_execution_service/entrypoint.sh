#!/bin/sh
# Entrypoint of the code execution service's container (privileged, with a
# private cgroup namespace and a read-only root file system). The only code
# that runs with privilege. It
#
#   1-4. delegates a cgroup subtree to the service the way systemd's
#        Delegate=yes would, and makes the service's state directory;
#   5.   takes away what uid 0 could misuse in a privileged container:
#        /proc/sys and the other kernel knobs under /proc, and all of /sys
#        but the cgroup tree, become read-only; /dev holds only the
#        character devices bwrap needs, so no block device is reachable;
#   6.   drops to uid 10001 holding only CAP_SETUID and CAP_SETGID, with
#        no-new-privs, and execs the sandbox spawner (code_sandbox_spawner,
#        next to the service binary given as $1) as PID 1.
#
# The spawner (code_execution_sandbox::spawner) is then the only process
# with a capability. It is undumpable, under its own seccomp filter
# (confine::UidGuard), and does three things: starts the service with no
# capabilities at all, starts each bwrap as a sandbox slot's uid when the
# service asks over a socket pair (it never writes an id map or runs
# anything but bwrap), and reaps orphans as PID 1. The service, which
# parses everything untrusted, holds nothing: a compromised service can't
# change its ids or map another host id into a user namespace of its own.
# Step 5 and the read-only root are the layer under that.
#
#   entrypoint.sh /app/svc                         (AWS: user data)
#   entrypoint.sh /app/out/code_execution_service  (local stack)
set -eu

service="${1:?usage: entrypoint.sh <service binary> [args...]}"
shift

SERVICE_UID=10001
CGROUP=/sys/fs/cgroup
STATE=/run/code-execution
# Memory the service itself keeps out of the sandboxes' aggregate cap.
SERVICE_RESERVE=$((1536 * 1024 * 1024))
SANDBOX_PIDS=8192

if [ "$(stat -fc %T "$CGROUP")" != cgroup2fs ]; then
  echo "code-execution entrypoint: $CGROUP is not cgroup v2" >&2
  exit 1
fi

# 1. Move every process here (just us) into a leaf, so the root may enable
#    controllers for its children (the no-internal-processes rule).
mkdir -p "$CGROUP/service"
for pid in $(cat "$CGROUP/cgroup.procs"); do
  echo "$pid" > "$CGROUP/service/cgroup.procs" 2>/dev/null || true
done
echo "+cpu +memory +pids" > "$CGROUP/cgroup.subtree_control"
echo 1000 > "$CGROUP/service/cpu.weight"

# 2. The sandboxes' parent: their aggregate memory and pids caps.
mkdir -p "$CGROUP/sandboxes"
echo "+cpu +memory +pids" > "$CGROUP/sandboxes/cgroup.subtree_control"
limit="$(cat "$CGROUP/memory.max")"
if [ "$limit" != max ] && [ "$limit" -gt "$SERVICE_RESERVE" ]; then
  echo $((limit - SERVICE_RESERVE)) > "$CGROUP/sandboxes/memory.max"
fi
echo "$SANDBOX_PIDS" > "$CGROUP/sandboxes/pids.max"

# 3. Delegate: the service makes sandbox cgroups under /sandboxes and moves
#    its children into them, which needs write access to the common
#    ancestor's cgroup.procs too.
chown "$SERVICE_UID:$SERVICE_UID" \
  "$CGROUP/sandboxes" \
  "$CGROUP/sandboxes/cgroup.procs" \
  "$CGROUP/sandboxes/cgroup.subtree_control" \
  "$CGROUP/sandboxes/cgroup.threads" \
  "$CGROUP/cgroup.procs"

# 4. The service's state: runtime files, declarations, sandbox sockets.
rm -rf "$STATE"
mkdir -m 0755 "$STATE"
chown "$SERVICE_UID:$SERVICE_UID" "$STATE"

# 5. Lock the kernel's knobs away from uid 0. Docker masks these for an
#    unprivileged container; a privileged one leaves them writable, and
#    uid 0 here is uid 0 on the host.
#
#    bwrap's own --proc needs a procfs with nothing locked over it somewhere
#    in this mount namespace (the kernel's mount_too_revealing check), so
#    mount a clean one first and bury its parent directory under an empty
#    read-only tmpfs: no path reaches it, and nothing without CAP_SYS_ADMIN
#    can unmount it. (The tmpfs must cover the parent, not the procfs
#    itself, or it would be a mount over the procfs.)
mkdir -p /run/sandbox-proc/proc
mount -t proc -o nosuid,nodev,noexec proc /run/sandbox-proc/proc
mount -t tmpfs -o ro,nosuid,nodev,noexec,mode=0,size=4k tmpfs /run/sandbox-proc
#    /proc/sys read-only, except /proc/sys/user: bwrap's --disable-userns
#    sets user.max_user_namespaces for its own user namespace through it.
#    The bind of /proc/sys/user comes before the remount, or it would
#    inherit read-only.
mount --bind /proc/sys /proc/sys
mount --bind /proc/sys/user /proc/sys/user
mount -o remount,bind,ro /proc/sys
for path in /proc/sysrq-trigger /proc/irq /proc/bus /proc/acpi /proc/scsi; do
  if [ -e "$path" ]; then
    mount --bind "$path" "$path"
    mount -o remount,bind,ro "$path"
  fi
done
#    /sys and anything mounted under it read-only, but the cgroup tree.
for mount_point in $(awk '$5 ~ "^/sys(/|$)" && $5 !~ "^/sys/fs/cgroup(/|$)" { print $5 }' /proc/self/mountinfo); do
  mount -o remount,bind,ro "$mount_point"
done
#    A /dev of only the nodes bwrap's --dev binds into a sandbox.
mount -t tmpfs -o nosuid,noexec,mode=0755,size=64k tmpfs /dev
mknod -m 666 /dev/null c 1 3
mknod -m 666 /dev/zero c 1 5
mknod -m 666 /dev/full c 1 7
mknod -m 666 /dev/random c 1 8
mknod -m 666 /dev/urandom c 1 9
mknod -m 666 /dev/tty c 5 0
ln -s /proc/self/fd /dev/fd
ln -s /proc/self/fd/0 /dev/stdin
ln -s /proc/self/fd/1 /dev/stdout
ln -s /proc/self/fd/2 /dev/stderr
mount -o remount,ro /dev

# 6. Drop to the service user for good, with the spawner as PID 1: it
#    reaps (killing a sandbox's cgroup kills both of its bwraps, and the
#    inner one is reparented to PID 1 when the outer dies first), passes
#    SIGTERM to the service alone, which drains, and exits with it. Only the
#    spawner keeps the ambient capabilities; it starts the service without.
spawner="$(dirname "$service")/code_sandbox_spawner"
exec setpriv \
  --reuid="$SERVICE_UID" --regid="$SERVICE_UID" --clear-groups \
  --inh-caps=-all,+setuid,+setgid \
  --ambient-caps=-all,+setuid,+setgid \
  --bounding-set=-all,+setuid,+setgid \
  --no-new-privs \
  "$spawner" "$service" "$@"
