## While you were working

{{notes}}

These reached this task while it was running or waiting, oldest first; a later one wins over an earlier one. Take them into account in the work you are doing now.

If one is from your owner, or from whoever asked for this task, and tells you to stop it or that it is no longer wanted, call it off with cancelJob for this task, `reason` `{ by: 'owner' }`, as the very last thing you do: your run ends as it returns, so post anything they should hear (that you've stopped, what was left half done) before it, never after, and don't call finishTask.
