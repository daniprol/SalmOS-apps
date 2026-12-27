-- Pulse: time to focus, time to rest, and what the day went into.
--
-- The clock is not in the model. It knows when the round ends (`ends_at`), and `view` counts from
-- the time of the computer. So a tick changes nothing by itself, and none can make the round longer:
-- it only looks if the time is up and asks for the next tick.

app = {
  id = "pulse",
  title = "Pulse",
  icon = "pulse",
  remember = { "phase", "left", "full", "round", "task", "log", "options" },
  -- `closing` comes before the window closes. The others are for agents, such as
  -- `start` with { value = "Write the report" }.
  messages = { "tick", "closing", "start", "pause", "skip" },
  fields = { start = { value = "what the person works on" } },
  views = { "Small", "Card" },
}

names = { focus = "Focus", short = "Short break", long = "Long break" }
-- The log keeps this much, so that it never gets slow.
max_days, max_entries = 90, 1000

function init()
  return {
    phase = "focus", -- or "short" or "long"
    left = 25 * 60, full = 25 * 60, -- seconds. While the time runs, `ends_at` counts and not `left`
    ends_at = nil,
    round = 1,
    task = "",
    log = {}, -- each one is { at = 1766860000, minutes = 25, task = "Write" }, the newest at the end
    options = { focus = 25, short = 5, long = 15, rounds = 4, goal = 2, auto = false },
    page = 1,
  }
end

---------------------------------------------------------------------------------------------------
-- What happens
---------------------------------------------------------------------------------------------------

function update(m, msg)
  if msg.type == "tick" then
    -- After a pause, the ticks from before it still arrive.
    if msg.ends_at ~= m.ends_at then return m end
    return go_on(m)
  elseif msg.type == "start" then
    if msg.value then m.task = msg.value end
    return start(m)
  elseif msg.type == "pause" or msg.type == "closing" then
    pause(m)
  elseif msg.type == "skip" then
    keep_time(m)
    next_phase(m)
  elseif msg.type == "again" then
    keep_time(m)
    set_phase(m, m.phase)
  elseif msg.type == "task" then
    m.task = msg.value
    if msg.submit and not m.ends_at then return start(m) end
  elseif msg.type == "today" then
    local task = by_task(m, day_of(os.time()))[msg.index]
    if task then m.task = task.name end
  elseif msg.type == "page" then
    m.page = msg.index
  elseif msg.type == "option" then
    set_option(m, msg.arg, msg.value)
  elseif msg.type == "auto" then
    m.options.auto = msg.checked
  elseif msg.type == "forget" then
    m.log = {}
  end
  return m
end

function start(m)
  if m.ends_at then return m end
  m.ends_at = os.time() + m.left
  return m, { next_tick(m) }
end

function pause(m)
  m.left = seconds_left(m)
  m.ends_at = nil
end

-- The time went on: to the next tick, or to the end of the round.
function go_on(m)
  if not m.ends_at then return m end
  if seconds_left(m) > 0 then return m, { next_tick(m) } end
  -- After a night with a closed lid it is long over, and nobody waits for the next part.
  local is_late = os.time() - m.ends_at > 60
  local done, round = m.phase, m.round
  keep_time(m)
  next_phase(m)
  local commands = {}
  if m.options.auto and not is_late then m, commands = start(m) end
  -- SalmOS 0.4.0 has no notifications yet.
  if cmd.notify then table.insert(commands, tell(m, done, round)) end
  return m, commands
end

-- On the full minutes, and more often in the last one.
function next_tick(m)
  local left = seconds_left(m)
  local step = left > 60 and 60 or 10
  local wait = left % step == 0 and step or left % step
  return cmd.schedule(wait * 1000, "tick", { ends_at = m.ends_at })
end

function tell(m, done, round)
  local title, text
  if done == "focus" then
    title = m.phase == "long" and "Time for a long break" or "Time for a break"
    text = ("Focus %d of %d is done. Rest for %s."):format(round, m.options.rounds, time_text(m.full))
  else
    title = "Back to focus"
    text = m.task ~= "" and "Next: " .. m.task or "The break is over."
  end
  return cmd.notify(title, text)
end

function set_phase(m, phase)
  m.phase, m.ends_at = phase, nil
  m.full = m.options[phase] * 60
  m.left = m.full
end

function next_phase(m)
  if m.phase == "focus" then
    set_phase(m, m.round >= m.options.rounds and "long" or "short")
  else
    m.round = m.phase == "long" and 1 or m.round + 1
    set_phase(m, "focus")
  end
end

-- Full minutes of focus count, also those of a round that ends early.
function keep_time(m)
  local minutes = (m.full - seconds_left(m)) // 60
  if m.phase ~= "focus" or minutes < 1 then return end
  local at = math.min(m.ends_at or os.time(), os.time())
  table.insert(m.log, { at = at, minutes = minutes, task = trim(m.task) })
  local oldest = os.time() - max_days * 24 * 3600
  while #m.log > max_entries or m.log[1].at < oldest do table.remove(m.log, 1) end
end

function set_option(m, name, value)
  if m.options[name] == nil or type(value) ~= "number" then return end
  m.options[name] = value
  -- A part that has begun keeps its length.
  if name == m.phase and not m.ends_at and m.left == m.full then set_phase(m, m.phase) end
end

---------------------------------------------------------------------------------------------------
-- Counting
---------------------------------------------------------------------------------------------------

function seconds_left(m)
  if not m.ends_at then return m.left end
  return math.max(0, m.ends_at - os.time())
end

function trim(text)
  return (text:gsub("%s+", " "):gsub("^ ", ""):gsub(" $", ""))
end

function day_of(time)
  return os.date("%Y-%m-%d", time)
end

function minutes_on(m, day)
  local sum = 0
  for _, entry in ipairs(m.log) do
    if day_of(entry.at) == day then sum = sum + entry.minutes end
  end
  return sum
end

-- { name, minutes, rounds } for each task since a day, the longest first.
function by_task(m, first_day)
  local tasks, known = {}, {}
  for _, entry in ipairs(m.log) do
    if day_of(entry.at) >= first_day then
      local task = known[entry.task]
      if not task then
        task = { name = entry.task, minutes = 0, rounds = 0 }
        known[entry.task] = task
        table.insert(tasks, task)
      end
      task.minutes, task.rounds = task.minutes + entry.minutes, task.rounds + 1
    end
  end
  table.sort(tasks, function(a, b)
    if a.minutes ~= b.minutes then return a.minutes > b.minutes end
    return a.name < b.name
  end)
  return tasks
end

-- Noon of the last seven days, today at the end. At noon no clock change moves it to another day.
function last_week()
  local now, days = os.date("*t"), {}
  for back = 6, 0, -1 do
    table.insert(days, os.time { year = now.year, month = now.month, day = now.day - back, hour = 12 })
  end
  return days
end

-- 45 min, 2 h, 1 h 15 min
function minutes_text(minutes)
  minutes = math.floor(minutes)
  local hours, rest = minutes // 60, minutes % 60
  if hours == 0 then return rest .. " min" end
  return rest == 0 and hours .. " h" or ("%d h %d min"):format(hours, rest)
end

function time_text(seconds)
  if seconds > 0 and seconds < 60 then return seconds .. " s" end
  return minutes_text((seconds + 59) // 60)
end

function task_text(name)
  return name == "" and "Without a name" or name
end

---------------------------------------------------------------------------------------------------
-- What the person sees
---------------------------------------------------------------------------------------------------

function view(m, name)
  if name then
    return Window("Pulse", { w = 280, h = 190, clock(m), buttons(m) })
  end
  local pages = { timer_page, week_page, options_page }
  -- The taskbar shows the title, so the time can be read from everywhere.
  local title = m.ends_at and time_text(seconds_left(m)) .. " left: Pulse" or "Pulse"
  return Window(title, {
    w = 380, h = 480,
    Tabs { id = "page", labels = { "Timer", "Week", "Options" }, selected_index = m.page,
      pages[m.page](m) },
  })
end

function clock(m)
  local left = seconds_left(m)
  local state = "Ready"
  if m.ends_at then
    state = "until " .. os.date("%H:%M", m.ends_at)
  elseif m.left < m.full then
    state = "Paused"
  end
  local name = names[m.phase]
  if m.phase == "focus" then name = ("%s %d of %d"):format(name, m.round, m.options.rounds) end
  return Column {
    gap = 6,
    Row { Text(name, "dim"), Text { state, style = "dim", align = "right" } },
    Text(time_text(left), "heading"),
    Progress(m.full - left, m.full),
  }
end

function buttons(m)
  local has_begun = m.ends_at or m.left < m.full
  return Row {
    m.ends_at and Button { id = "pause", label = "Pause", icon = "pause" }
      or Button { id = "start", label = has_begun and "Resume" or "Start", icon = "play",
        kind = "primary" },
    Button { id = "skip", label = m.phase == "focus" and "To the break" or "Skip", icon = "forward" },
    Button { id = "again", icon = "reload", tip = "Start this part again", disabled = not has_begun },
  }
end

function timer_page(m)
  local today = by_task(m, day_of(os.time()))
  local items, notes = {}, {}
  for i, task in ipairs(today) do
    items[i], notes[i] = task_text(task.name), minutes_text(task.minutes)
  end
  return Column {
    gap = 12,
    Group("", { clock(m) }),
    Input { id = "task", value = m.task, placeholder = "What do you work on?" },
    buttons(m),
    Row { Text("Today", "strong"), Text { goal_text(m), style = "dim", align = "right" } },
    #items == 0 and Text("Your first round appears here.", "dim")
      or List { id = "today", items = items, notes = notes },
  }
end

function goal_text(m)
  local done = minutes_text(minutes_on(m, day_of(os.time())))
  if m.options.goal == 0 then return done end
  return done .. " of " .. minutes_text(m.options.goal * 60)
end

function week_page(m)
  local days, values, labels, sum = last_week(), {}, {}, 0
  for i, day in ipairs(days) do
    local minutes = minutes_on(m, day_of(day))
    values[i], labels[i], sum = minutes / 60, os.date("%a", day), sum + minutes
  end
  local rows = {}
  for i, task in ipairs(by_task(m, day_of(days[1]))) do
    rows[i] = { task_text(task.name), tostring(task.rounds), minutes_text(task.minutes) }
  end
  local goal = m.options.goal
  return Column {
    gap = 12,
    Row { Text(minutes_text(sum), "heading"), Text { "in seven days", style = "dim", align = "right" } },
    Chart { kind = "bars", values = values, labels = labels,
      max = math.max(goal * 1.2, 0.5, table.unpack(values)), limit = goal > 0 and goal or nil },
    #rows == 0 and Text("Each round that you finish counts, and so do the minutes of one that you skip.", "dim")
      or Table { id = "week", headers = { "Task", "Rounds", "Time" }, rows = rows },
  }
end

function options_page(m)
  local o = m.options
  return Column {
    gap = 12,
    option("focus", "Focus", minutes_text(o.focus), { 5, 90, 5 }, o),
    option("short", "Short break", minutes_text(o.short), { 1, 30, 1 }, o),
    option("long", "Long break", minutes_text(o.long), { 5, 60, 5 }, o),
    option("rounds", "Long break after", o.rounds .. (o.rounds == 1 and " round" or " rounds"), { 1, 8, 1 }, o),
    option("goal", "Goal for a day", o.goal == 0 and "none" or minutes_text(o.goal * 60), { 0, 10, 0.5 }, o),
    Checkbox { id = "auto", label = "Start the next part by itself", checked = o.auto },
    Separator(),
    Button { id = "forget", label = "Forget all times", icon = "trash", disabled = #m.log == 0 },
  }
end

function option(name, label, value, range, options)
  return Column {
    gap = 2,
    Row { Text(label), Text { value, style = "dim", align = "right" } },
    Slider { id = "option:" .. name, value = options[name], min = range[1], max = range[2], step = range[3] },
  }
end
