You handed yourself this task earlier, to do in a run of its own. Do it now. Commit and push your notes often, as you go, a step at a time, with git's `commit` then `push`; code still goes through a worktree and `land`.

{{task}}

{{report}}

Its task id is {{id}}. When you hit something you can't get past (a check you can't pass, an answer only a person has), say so with reportProgress, kind "blocker", in a plain line. If you can work around it, keep going; if only a person's answer gets you past it, end the run there without finishTask: the task waits, and starts again with their answer as soon as they reply. A big step worth knowing, never routine progress, is reportProgress kind "milestone". Everything you post in this run is about this task alone: never restate what another task is waiting on. Unless you are ending on such a blocker, end with finishTask exactly once, outcome "done" or "failed": its text is your final word to whoever asked (the result, or what stopped you), in two sentences at most, not in a separate message. If a run that isn't waiting on a person ends without it, they are told you stopped without finishing.
