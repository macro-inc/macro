-- Counts one action in the current minute and returns how many actions each
-- trailing window holds, this one included.
--
-- KEYS[1]  hash of unix minute -> actions counted in that minute
-- ARGV[1]  the current unix minute
-- ARGV[2…] window lengths in minutes; the counts come back in the same order
--
-- A window of n minutes is the current minute and the n - 1 before it.
-- Minutes older than the longest window are deleted as they are passed over,
-- so the hash never holds more than that many fields, and the whole hash
-- expires once the longest window passes with no action. A minute more than
-- one ahead of `now` is deleted too: it comes from a clock that jumped, and
-- kept, it would count in every window until real time caught up with it.
local now = tonumber(ARGV[1])

local windows = {}
local longest = 0
for i = 2, #ARGV do
  local window = tonumber(ARGV[i])
  windows[#windows + 1] = window
  if window > longest then
    longest = window
  end
end

redis.call('HINCRBY', KEYS[1], ARGV[1], 1)
redis.call('EXPIRE', KEYS[1], longest * 60)

local counts = {}
for w = 1, #windows do
  counts[w] = 0
end

local minutes = redis.call('HGETALL', KEYS[1])
for i = 1, #minutes, 2 do
  local age = now - tonumber(minutes[i])
  if age >= longest or age < -1 then
    redis.call('HDEL', KEYS[1], minutes[i])
  else
    -- The minute after `now` (a caller whose clock runs a little fast) is
    -- recent: it counts in every window.
    local count = tonumber(minutes[i + 1])
    for w = 1, #windows do
      if age < windows[w] then
        counts[w] = counts[w] + count
      end
    end
  end
end

return counts
