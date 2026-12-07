"""What the agent's input gates share: whether a person drives the agent's screen.

The harness writes `/run/macro-agent-screen/driver` before a take-over counts
and removes it on the hand-back; the display gate (`macro-agent-xgate.py`) and
the DevTools gate (`macro-agent-cdpgate.py`) read it here.
"""

import os
import sys
import time

# How long a read of the driver file is trusted: a take-over is seen within this.
DRIVER_FRESH_SECONDS = 0.1


def log(message: str) -> None:
    print(message, file=sys.stderr, flush=True)


class Driver:
    """Whether a person drives, from the harness's file, read at most every DRIVER_FRESH_SECONDS.

    Only a missing file in a directory that is there means nobody drives;
    anything else holds the agent's input back.
    """

    def __init__(self, path: str):
        self.path = path
        self.checked = float("-inf")
        self.value = True
        # What was last logged: "driving", "not driving" or an error's name.
        self.state: str | None = None

    def read(self) -> tuple[bool, str]:
        try:
            os.stat(self.path)
            return True, "driving"
        except FileNotFoundError:
            pass
        except OSError as error:
            return True, type(error).__name__
        try:
            os.stat(os.path.dirname(self.path))
            return False, "not driving"
        except OSError as error:
            return True, type(error).__name__

    def driving(self) -> bool:
        now = time.monotonic()
        if now - self.checked >= DRIVER_FRESH_SECONDS:
            self.value, state = self.read()
            self.checked = now
            if state != self.state:
                self.state = state
                if state == "driving":
                    log("a person drives: the agent's input is held")
                elif state == "not driving":
                    log("nobody drives: the agent's input passes")
                else:
                    log(f"can't read the driver state ({state}): the agent's input is held")
        return self.value
