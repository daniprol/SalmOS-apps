-- Cloud Status: what your Cloudflare account does now, and what goes wrong there.
--
-- It has no key and can change nothing. SalmOS keeps the key on the page Connections, and all that this app
-- gets are the answers of the reading tools in `services`. It needs `fs_read` only to open a file in Code.
--
-- Everything goes one way: a page `wants` some data, each kind of data is one entry in `sources` with its
-- question and what to keep of the answer, and `view` shows what was kept. The questions wait in `m.queue`,
-- because a command that fails doesn't say which one it was. Made-up data goes the same way.
--
-- Another window can show one Worker of it, or all of them in short, with a `Part`. That is this app too, with
-- `m.part` and views of its own.

app = {
  id = "cloud-status",
  title = "Cloud Status",
  icon = "globe",
  capabilities = { "ask_agent", "fs_read" },
  services = {
    "cloudflare.accounts_list", "cloudflare.workers_list", "cloudflare.workers_deployments_list",
    "cloudflare.o11y_telemetry_query", "cloudflare.o11y_issues_list", "cloudflare.o11y_issues_occurrences",
    "cloudflare.d1_list", "cloudflare.d1_insights_databases", "cloudflare.d1_insights_queries",
    "cloudflare.r2_buckets_list", "cloudflare.r2_buckets_metrics_list",
  },
  -- SalmOS sends `files_changed` when the window opens. It is the only sign of that.
  messages = { "tick", "files_changed", "open_worker" },
  fields = { open_worker = { value = "the name of a Worker" } },
  parts = { status = "the name of a Worker, or nothing for all of them in short" },
  remember = { "accounts", "account", "range", "every", "looked_at", "folders", "made_up" },
}

ranges = {
  { name = "Last hour", seconds = 3600, bars = 12, clock = "%H:%M" },
  { name = "Last 24 hours", seconds = 24 * 3600, bars = 24, clock = "%H:%M" },
  { name = "Last 7 days", seconds = 7 * 24 * 3600, bars = 28, clock = "%a %d" },
}
pauses = {
  { name = "Every 5 minutes", minutes = 5 },
  { name = "Every 15 minutes", minutes = 15 },
  { name = "Only when I ask" },
}
-- Who closes the page before the answer is there has no error of the Worker.
no_failure = { ok = true, canceled = true, responseStreamDisconnected = true }

function init()
  return {
    accounts = {}, account = "", -- { id, name }, and the id of the open one
    range = 2, every = 1,
    page = 1,
    made_up = false,
    queue = {}, -- what is still to be asked, the first one is on its way
    loaded = {}, problems = {}, -- by the name of the source
    timer = 0, -- only the tick with this number counts
    updated = nil, looked_at = 0, -- when the last answer came, and when the errors were last looked at
    workers = {}, traffic = {}, speed = {}, -- the last two by the name of the Worker
    issues = {}, occurrences = {},
    databases = {}, usage = {}, queries = {}, buckets = {}, stored = nil,
    worker = nil, deployments = {}, logs = {}, search = "", only_errors = false,
    issue = nil,
    part = nil, -- in another window: the Worker that it asks for, or "" for all of them
    folders = {}, -- where the code of a Worker is in the workspace, by its name
  }
end

---------------------------------------------------------------------------------------------------
-- What the app asks for, and what it keeps
---------------------------------------------------------------------------------------------------

sources = {
  accounts = {
    tool = "accounts_list",
    question = function() return { query = { per_page = 50 } } end,
    keep = function(m, list)
      m.accounts = pick(list, 50, function(it) return { id = it.id, name = it.name } end)
      local is_there = find(m.accounts, "id", m.account)
      m.account = is_there and m.account or (m.accounts[1] or { id = "" }).id
    end,
  },
  workers = {
    tool = "workers_list",
    question = function(m) return { path = path(m), query = { per_page = 100, order_by = "deployed_on" } } end,
    keep = function(m, list)
      m.workers = pick(list, 100, function(it)
        local seen = it.observability or {}
        return {
          name = it.name,
          deployed = time_of(it.deployed_on or it.updated_on),
          has_logs = seen.enabled == true or (seen.logs or {}).enabled == true,
        }
      end)
      if m.part then choose_worker(m) end
    end,
  },
  traffic = {
    tool = "o11y_telemetry_query", has_range = true,
    question = function(m)
      return telemetry(m, {
        view = "calculations", chart = true, granularity = ranges[m.range].bars, limit = 500,
        parameters = {
          filters = { only("$metadata.type", "cf-worker-event") },
          calculations = { { operator = "count", alias = "requests" } },
          groupBys = { by("$metadata.service"), by("$workers.outcome") },
          limit = 500,
        },
      })
    end,
    keep = function(m, result) keep_traffic(m, result) end,
  },
  speed = {
    tool = "o11y_telemetry_query", has_range = true,
    question = function(m)
      return telemetry(m, {
        view = "calculations", ignoreSeries = true, limit = 200,
        parameters = {
          filters = { only("$metadata.type", "cf-worker-event") },
          calculations = {
            { operator = "median", key = "$workers.wallTimeMs", keyType = "number", alias = "usual" },
            { operator = "p99", key = "$workers.wallTimeMs", keyType = "number", alias = "slow" },
          },
          groupBys = { by("$metadata.service") },
          limit = 200,
        },
      })
    end,
    keep = function(m, result)
      m.speed = {}
      for _, calculation in ipairs(result.calculations or {}) do
        for _, group in ipairs(calculation.aggregates or {}) do
          local name = group_value(group, "$metadata.service")
          m.speed[name] = m.speed[name] or {}
          m.speed[name][calculation.alias or "slow"] = group.value
        end
      end
    end,
  },
  issues = {
    tool = "o11y_issues_list",
    question = function(m)
      return { path = path(m), query = { status = "active", orderBy = "lastObserved", order = "desc", perPage = 50 } }
    end,
    keep = function(m, list)
      m.issues = pick(list, 50, function(it)
        return {
          id = it.id, title = short(it.title, 300), worker = it.service, count = it.count,
          first = seconds(it.firstObserved), last = seconds(it.lastObserved),
        }
      end)
      return tell_new(m)
    end,
  },
  occurrences = {
    tool = "o11y_issues_occurrences",
    question = function(m)
      return { path = { account_id = m.account, issueId = m.issue }, query = { per_page = 10 } }
    end,
    keep = function(m, list)
      m.occurrences = pick(list, 10, function(it)
        local call = it.invocation or {}
        local trail = {}
        for _, step in ipairs(it.trail or {}) do
          if step.type == "log" and #trail < 10 then table.insert(trail, short(step.message, 300)) end
        end
        return {
          at = seconds(it.timestamp),
          where = trim((call.method or call.type or "") .. " " .. (call.path or call.cron or call.queue or "")),
          status = call.statusCode,
          name = it.error.name, message = short(it.error.message, 1000),
          stack = short(it.error.stack or "", 3000),
          trail = trail,
        }
      end)
    end,
  },
  deployments = {
    tool = "workers_deployments_list",
    question = function(m)
      return { path = { account_id = m.account, script_name = m.worker }, query = { per_page = 5 } }
    end,
    keep = function(m, result)
      m.deployments = pick(result.deployments, 5, function(it)
        local notes = it.annotations or {}
        return {
          at = time_of(it.created_on), by = it.author_email or it.source,
          text = short(notes["workers/message"] or notes["workers/triggered_by"] or "", 200),
        }
      end)
    end,
  },
  logs = {
    tool = "o11y_telemetry_query", has_range = true,
    question = function(m)
      local filters = { only("$metadata.service", m.worker) }
      if m.only_errors then
        table.insert(filters, { key = "$metadata.error", operation = "exists", type = "string" })
      end
      local words = trim(m.search)
      return telemetry(m, {
        view = "events", limit = 50,
        parameters = { filters = filters, needle = words ~= "" and { value = words } or nil },
      })
    end,
    keep = function(m, result)
      m.logs = pick((result.events or {}).events, 50, function(it)
        local about = it["$metadata"] or {}
        local text = about.error or about.message or about.trigger or ""
        return {
          at = seconds(it.timestamp), text = short(text, 500),
          level = about.error and "error" or about.level or "",
        }
      end)
    end,
  },
  databases = {
    tool = "d1_list",
    question = function(m) return { path = path(m), query = { per_page = 100 } } end,
    keep = function(m, list)
      m.databases = pick(list, 100, function(it)
        return { id = it.uuid, name = it.name, size = it.file_size, tables = it.num_tables }
      end)
    end,
  },
  usage = {
    tool = "d1_insights_databases", has_range = true,
    question = function(m) return { path = path(m), query = { since = since(m), limit = 100 } } end,
    keep = function(m, list)
      m.usage = {}
      for _, it in ipairs(list) do
        m.usage[it.database_id] = { queries = it.queries, read = it.rows_read, written = it.rows_written }
      end
    end,
  },
  queries = {
    tool = "d1_insights_queries", has_range = true,
    question = function(m) return { path = path(m), query = { since = since(m), limit = 10 } } end,
    keep = function(m, list)
      m.queries = pick(list, 10, function(it)
        return {
          database = it.database_id, text = short(it.query:gsub("%s+", " "), 300),
          times = it.executions, read = it.rows_read, ms = it.avg_duration_ms,
        }
      end)
    end,
  },
  buckets = {
    tool = "r2_buckets_list",
    question = function(m) return { path = path(m), query = { per_page = 100 } } end,
    keep = function(m, result)
      m.buckets = pick(result.buckets, 100, function(it)
        return { name = it.name, place = it.location, made = time_of(it.creation_date) }
      end)
    end,
  },
  stored = {
    tool = "r2_buckets_metrics_list",
    question = function(m) return { path = path(m) } end,
    keep = function(m, result)
      m.stored = { bytes = 0, objects = 0 }
      for _, class in pairs(result) do
        for _, part in pairs(type(class) == "table" and class or {}) do
          m.stored.bytes = m.stored.bytes + (part.payloadSize or 0) + (part.metadataSize or 0)
          m.stored.objects = m.stored.objects + (part.objects or 0)
        end
      end
    end,
  },
}

function wants(m)
  if m.page == 4 then return { "databases", "usage", "queries", "buckets", "stored" } end
  local names = { "workers", "traffic", "speed", "issues" }
  if m.part then
    if m.worker then table.insert(names, "deployments") end
    if m.issue then table.insert(names, "occurrences") end
  elseif m.page == 2 and m.worker then
    table.insert(names, "deployments")
    table.insert(names, "logs")
  elseif m.page == 3 and m.issue then
    table.insert(names, "occurrences")
  end
  return names
end

-- The number of requests and failures of each Worker, all of them and in each bar of the charts.
function keep_traffic(m, result)
  m.traffic = {}
  local bars = ranges[m.range].bars
  local step = ranges[m.range].seconds / bars
  local start = m.asked_until - ranges[m.range].seconds
  local calculation = (result.calculations or {})[1] or {}
  local function entry(group)
    local name = group_value(group, "$metadata.service")
    if not m.traffic[name] then
      m.traffic[name] = { requests = 0, failed = 0, bars = zeros(bars), failed_bars = zeros(bars) }
    end
    return m.traffic[name], not no_failure[group_value(group, "$workers.outcome")]
  end
  for _, group in ipairs(calculation.aggregates or {}) do
    local traffic, is_failure = entry(group)
    traffic.requests = traffic.requests + group.value
    if is_failure then traffic.failed = traffic.failed + group.value end
  end
  for index, point in ipairs(calculation.series or {}) do
    local at = time_of(point.time)
    local bar = at and (at - start) // step + 1 or index
    bar = math.floor(math.max(1, math.min(bars, bar)))
    for _, group in ipairs(point.data or {}) do
      local traffic, is_failure = entry(group)
      traffic.bars[bar] = traffic.bars[bar] + group.value
      if is_failure then traffic.failed_bars[bar] = traffic.failed_bars[bar] + group.value end
    end
  end
end

function path(m) return { account_id = m.account } end

function since(m)
  m.asked_until = os.time()
  return os.date("!%Y-%m-%dT%H:%M:%SZ", m.asked_until - ranges[m.range].seconds)
end

-- A question to the logs. `dry` means that Cloudflare doesn't keep the result.
function telemetry(m, body)
  m.asked_until = os.time()
  m.number = (m.number or 0) + 1
  body.queryId = "cloud-status-" .. m.number
  body.dry = true
  body.timeframe = { from = (m.asked_until - ranges[m.range].seconds) * 1000, to = m.asked_until * 1000 }
  return { path = path(m), body = body }
end

function only(key, value) return { key = key, operation = "eq", type = "string", value = value } end

function by(key) return { type = "string", value = key } end

function group_value(group, key)
  for _, it in ipairs(group.groups or {}) do
    if it.key == key then return tostring(it.value) end
  end
  return "?"
end

---------------------------------------------------------------------------------------------------
-- What happens
---------------------------------------------------------------------------------------------------

-- Each message has a function of the same name in `on`. It returns the model, which can be a new one, and the
-- commands. Messages without a function change nothing.
on = {}

function update(m, msg)
  local does = on[msg.type]
  if not does then return m end
  return does(m, msg)
end

function on.service_answered(m, msg)
  return answered(m, msg)
end

function on.effect_failed(m, msg)
  if msg.cmd == "use_service" then return failed(m, msg.error) end
  return m
end

function on.files_changed(m)
  -- The window has just opened, and it worked before.
  if m.account ~= "" and not m.updated and #m.queue == 0 and not next(m.problems) then return load(m, true) end
  return m
end

-- Another window shows this app, and `show` is the name of a Worker, or nothing.
function on.part(m, msg)
  m.part = trim(msg.show or "")
  m.worker, m.issue = m.part ~= "" and m.part or nil, nil
  m.deployments, m.problems = {}, {}
  return load(m, true)
end

function on.part_issues(m, msg)
  local issue = part_issues(m)[msg.index]
  if not issue then return m end
  m.issue, m.occurrences, m.loaded.occurrences = issue.id, {}, nil
  return load(m)
end

function on.tick(m, msg)
  if msg.timer == m.timer then return load(m, true) end
  return m
end

function on.reload(m, msg)
  if msg.type == "connect" and m.made_up then m = keep_choices(m) end
  m.problems = {}
  return load(m, true)
end

on.connect = on.reload

function on.made_up(m)
  m = keep_choices(m)
  m.made_up, m.accounts, m.account = true, {}, ""
  return load(m, true)
end

function on.account(m, msg)
  local other = keep_choices(m)
  other.made_up, other.account = m.made_up, m.accounts[msg.index].id
  return load(other, true)
end

function on.range(m, msg)
  m.range = msg.index
  for name, source in pairs(sources) do
    if source.has_range then m.loaded[name] = nil end
  end
  return load(m, true)
end

function on.every(m, msg)
  m.every = msg.index
  return m, { next_tick(m) }
end

function on.page(m, msg)
  m.page = msg.index
  return load(m)
end

function on.workers(m, msg)
  return open_worker(m, sorted_workers(m)[msg.index])
end

on.busiest = on.workers

function on.open_worker(m, msg)
  return open_worker(m, find(m.workers, "name", msg.arg or msg.value))
end

function on.back(m)
  if m.part and m.issue then m.issue = nil else m.worker = nil end
  return m
end

function on.issues(m, msg)
  local issue = m.issues[msg.index]
  if not issue then return m end
  m.page, m.issue, m.occurrences, m.loaded.occurrences = 3, issue.id, {}, nil
  return load(m)
end

on.newest = on.issues

function on.search(m, msg)
  m.search = msg.value
  if msg.submit then return load_again(m, "logs") end
  return m
end

function on.only_errors(m, msg)
  m.only_errors = msg.checked
  return load_again(m, "logs")
end

function on.folder(m, msg)
  local issue = find(m.issues, "id", m.issue)
  if issue then m.folders[issue.worker] = trim(msg.value):gsub("/+$", "") end
  return m
end

function on.open_code(m)
  local issue, place = find(m.issues, "id", m.issue), place_in(m.occurrences[1])
  if issue and place then return m, { cmd.open(path_in(m.folders[issue.worker], place.file), place.line) } end
  return m
end

function on.ask(m)
  return m, { ask_about(m) }
end

-- A new start with the same choices.
function keep_choices(m)
  local new = init()
  new.range, new.every, new.page = m.range, m.every, m.page
  new.timer, new.number, new.looked_at = m.timer, m.number, m.looked_at
  new.folders = m.folders
  new.part, new.worker = m.part, m.part and m.part ~= "" and m.part or nil
  if not m.made_up then new.accounts, new.account = m.accounts, m.account end
  return new
end

function open_worker(m, worker)
  if not worker then return m end
  m.page, m.worker = 2, worker.name
  if m.part then m.issue = nil end
  m.deployments, m.logs, m.search = {}, {}, ""
  m.loaded.deployments, m.loaded.logs = nil, nil
  return load(m)
end

-- The Worker that a part asks for, also when somebody wrote its name a little differently.
function choose_worker(m)
  if not m.worker then return end
  local function named(is_it)
    for _, worker in ipairs(m.workers) do
      if is_it(worker.name:lower(), m.worker:lower()) then return worker.name end
    end
  end
  m.worker = named(function(name, wanted) return name == wanted end)
    or named(function(name, wanted) return name:find(wanted, 1, true) end)
  if m.worker then return end
  for i = #m.queue, 1, -1 do
    if m.queue[i].name == "deployments" then table.remove(m.queue, i) end
  end
end

function load_again(m, name)
  m.loaded[name], m.problems[name] = nil, nil
  return load(m)
end

-- Asks for what the page wants and doesn't have yet, or for all of it `again`.
function load(m, again)
  local is_busy = #m.queue > 0 and not again
  if again then m.queue = {} end
  local names = m.account ~= "" and wants(m) or { "accounts" }
  for _, name in ipairs(names) do
    -- What failed waits until the person asks again.
    local is_new = again or not m.loaded[name]
    if is_new and not m.problems[name] and not is_waiting(m, name) then table.insert(m.queue, { name = name }) end
  end
  if m.made_up then return answer_made_up(m) end
  local commands = {}
  if not is_busy then commands = { next_question(m) } end
  if again then table.insert(commands, next_tick(m)) end
  return m, commands
end

-- What is on its way can have an old question, so it doesn't count.
function is_waiting(m, name)
  for i, it in ipairs(m.queue) do
    if it.name == name and (i > 1 or not it.id) then return true end
  end
  return false
end

function next_question(m)
  local first = m.queue[1]
  if not first then return nil end
  local source = sources[first.name]
  local question = source.question(m)
  local tool = "cloudflare." .. source.tool
  first.id = id_of(tool, question)
  return cmd.use_service(tool, question)
end

-- What tells two questions apart.
function id_of(tool, question)
  local where, about, body = question.path or {}, question.query or {}, question.body or {}
  local parts = { tool, where.account_id or "", where.script_name or where.issueId or "", about.since or body.queryId or "" }
  return table.concat(parts, " ")
end

function next_tick(m)
  m.timer = m.timer + 1
  local minutes = pauses[m.every].minutes
  return minutes and not m.made_up and cmd.schedule(minutes * 60 * 1000, "tick", { timer = m.timer }) or nil
end

function answered(m, msg)
  local first = m.queue[1]
  -- It can be the answer to a question from before the last start.
  if not first or first.id ~= id_of(msg.tool, msg.arguments) then return m end
  table.remove(m.queue, 1)
  local commands = keep_answer(m, first.name, msg.answer)
  table.insert(commands, next_question(m))
  return m, commands
end

function keep_answer(m, name, answer)
  local result = type(answer) == "table" and answer.result
  if type(result) ~= "table" then
    m.problems[name] = "Cloudflare answered something that this app doesn't understand."
    return {}
  end
  m.loaded[name], m.problems[name], m.updated = true, nil, os.time()
  if name == "accounts" then
    keep_accounts(m, result)
    return {}
  end
  return { sources[name].keep(m, result) }
end

function keep_accounts(m, list)
  sources.accounts.keep(m, list)
  if m.account == "" then
    m.problems.accounts = "This key sees no account. Give it the right to read Account Settings."
    return
  end
  for _, name in ipairs(wants(m)) do table.insert(m.queue, { name = name }) end
end

function failed(m, why)
  local first = table.remove(m.queue, 1)
  if not first then return m end
  m.problems[first.name] = why
  return m, { next_question(m) }
end

-- Says that there is an error which was not there the last time.
function tell_new(m)
  local before, new = m.looked_at, {}
  m.looked_at = os.time()
  -- A part says nothing, or the same error would be told twice.
  if m.part or m.made_up or before == 0 then return nil end
  for _, issue in ipairs(m.issues) do
    if issue.first and issue.first > before then table.insert(new, issue) end
  end
  -- SalmOS 0.4.0 has no notifications yet.
  if #new == 0 or not cmd.notify then return nil end
  local title = #new == 1 and "New error in " .. new[1].worker or #new .. " new errors"
  return cmd.notify(title, short(new[1].title, 120))
end

-- The first place of a stack trace that is in the person's own code, such as `(src/discount.ts:41:23)`.
function place_in(occurrence)
  for line in ((occurrence or {}).stack or ""):gmatch("[^\n]+") do
    local file, number = line:match("%(([^()]+):(%d+):%d+%)%s*$")
    if not file then file, number = line:match("^%s*at ([^%s()]+):(%d+):%d+%s*$") end
    if file and not file:find("node_modules", 1, true) and not file:find("^%a+:") then
      return { file = file:gsub("^%.?/+", ""), line = math.tointeger(tonumber(number)) }
    end
  end
end

function path_in(folder, file) return (folder or "") == "" and file or folder .. "/" .. file end

function ask_about(m)
  local issue, last = find(m.issues, "id", m.issue), m.occurrences[1]
  if not issue then return nil end
  local lines = { issue.title, "Worker: " .. issue.worker, "Times: " .. issue.count }
  if last then
    table.insert(lines, last.where)
    table.insert(lines, last.stack ~= "" and last.stack or last.message)
    for _, line in ipairs(last.trail) do table.insert(lines, "log: " .. line) end
  end
  return cmd.ask("Explain this error of my Cloudflare Worker: what most likely causes it, and how to fix it. "
    .. "If its code is in the workspace, find the place.", table.concat(lines, "\n"))
end

---------------------------------------------------------------------------------------------------
-- Made-up data, in the words of Cloudflare. It goes the same way as real data, and the tests use it too.
---------------------------------------------------------------------------------------------------

shop = {
  -- name, requests in an hour, the share that fails, usual and slowest time, days since it was deployed
  { "shop-api", 5200, 0.0006, 24, 310, 0.12 }, { "images", 3900, 0, 9, 85, 21 },
  { "checkout", 640, 0.021, 88, 1450, 0.4 }, { "newsletter", 35, 0, 140, 720, 9 },
  { "nightly-report", 4, 0, 2100, 6400, 33 }, { "old-landing-page", 0, 0, 0, 0, 410 },
}

function answer_made_up(m)
  while m.queue[1] do
    local name = table.remove(m.queue, 1).name
    keep_answer(m, name, { success = true, errors = {}, messages = {}, result = made_up(name, sources[name].question(m), m) })
  end
  return m
end

function utc(days_ago) return os.date("!%Y-%m-%dT%H:%M:%SZ", math.floor(os.time() - days_ago * 86400)) end

function made_up(name, question, m)
  local range, now = ranges[m.range], os.time() * 1000
  local hours = range.seconds / 3600
  if name == "accounts" then
    return { { id = "0123456789abcdef0123456789abcdef", name = "Harbor Coffee" } }
  elseif name == "workers" then
    return pick(shop, 9, function(it)
      return { id = it[1], name = it[1], created_on = utc(500), updated_on = utc(it[6]), deployed_on = utc(it[6]),
        observability = { enabled = it[2] > 0 } }
    end)
  elseif name == "traffic" then
    return { calculations = { made_up_traffic(range) } }
  elseif name == "speed" then
    local calculations = { { alias = "usual", calculation = "median" }, { alias = "slow", calculation = "p99" } }
    for i, calculation in ipairs(calculations) do
      calculation.series, calculation.aggregates = {}, {}
      for _, it in ipairs(shop) do
        if it[2] > 0 then table.insert(calculation.aggregates, group(it[3 + i], { ["$metadata.service"] = it[1] })) end
      end
    end
    return { calculations = calculations }
  elseif name == "issues" then
    local function issue(id, worker, title, count, first, last)
      return { id = id, service = worker, title = title, type = "exception", status = "active", count = count, activity = {},
        firstObserved = now - first * 60000, lastObserved = now - last * 60000, statusUpdated = now, created = now, updated = now }
    end
    return {
      issue("i1", "checkout", "TypeError: Cannot read properties of undefined (reading 'total')", 318, 560, 3),
      issue("i2", "shop-api", "D1_ERROR: too many SQL variables at offset 612", 74, 2900, 41),
      issue("i3", "checkout", "Error: payment provider timed out after 10000 ms", 12, 9100, 190),
    }
  elseif name == "occurrences" then
    return made_up_occurrences(question.path.issueId, now)
  elseif name == "deployments" then
    local worker = find(shop, 1, question.path.script_name)
    local function deployment(id, days, text)
      return { id = id, created_on = utc(days), source = "wrangler", strategy = "percentage", versions = {},
        author_email = "ana@harbor-coffee.example", annotations = { ["workers/message"] = text } }
    end
    return { deployments = {
      deployment("d1", worker[6], "Show the discount in the basket"), deployment("d2", worker[6] + 6, "Update packages"),
    } }
  elseif name == "logs" then
    return { events = { events = made_up_logs(question.body, now) } }
  elseif name == "databases" then
    local function database(id, size, tables)
      return { uuid = id, name = id, created_at = utc(300), version = "production", num_tables = tables, file_size = size }
    end
    return { database("shop", 412e6, 23), database("newsletter", 38e6, 4), database("shop-preview", 9e6, 23) }
  elseif name == "usage" then
    local function usage(id, queries, read, written)
      return { database_id = id, database_name = id, queries = math.floor(queries * hours), rows_read = math.floor(read * hours),
        rows_written = math.floor(written * hours) }
    end
    return { usage("shop", 9400, 1.9e6, 2100), usage("newsletter", 70, 8800, 35) }
  elseif name == "queries" then
    local function query(id, text, times, read, ms)
      return { database_id = id, query = text, executions = math.floor(times * hours), rows_read = math.floor(read * hours),
        rows_returned = 1, rows_written = 0, avg_duration_ms = ms, total_duration_ms = math.floor(times * hours) * ms }
    end
    return {
      query("shop", "SELECT * FROM orders WHERE email = ? ORDER BY made_at DESC", 210, 1.5e6, 46.2),
      query("shop", "SELECT id, name, price FROM products WHERE category = ?", 5100, 306000, 1.4),
      query("newsletter", "SELECT email FROM readers WHERE confirmed = 1", 1, 8800, 12.8),
    }
  elseif name == "buckets" then
    local function bucket(id, place, days)
      return { name = id, location = place, creation_date = utc(days), storage_class = "Standard", jurisdiction = "default" }
    end
    return { buckets = { bucket("product-photos", "weur", 480), bucket("invoices", "weur", 300), bucket("backups", "eeur", 120) } }
  elseif name == "stored" then
    local none = { payloadSize = 0, metadataSize = 0, objects = 0 }
    return {
      standard = { published = { payloadSize = 61.3e9, metadataSize = 4.1e6, objects = 48210 }, uploaded = none },
      infrequentAccess = { published = { payloadSize = 212e9, metadataSize = 9e3, objects = 118 }, uploaded = none },
    }
  end
end

function group(value, names)
  local groups = {}
  for key, name in pairs(names) do table.insert(groups, { key = key, value = name }) end
  return { value = value, count = value, interval = 1, sampleInterval = 1, groups = groups }
end

-- More in the afternoon than at night, and a wave of errors in `checkout` since the last deployment.
function made_up_traffic(range)
  local step = range.seconds / range.bars
  local series, sums = {}, {}
  for bar = 1, range.bars do
    local at = os.time() - range.seconds + (bar - 1) * step
    local data = {}
    for i, it in ipairs(shop) do
      local day = 1 + 0.55 * math.sin((at % 86400) / 86400 * 2 * math.pi - 2.4) + 0.08 * math.sin(bar * (i + 2.3))
      local requests = math.floor(it[2] * step / 3600 * day + 0.5)
      local is_new = os.time() - at < it[6] * 86400
      local failed = math.floor(requests * it[3] * (is_new and 1.6 or 0.15) + 0.5)
      for outcome, value in pairs { ok = requests - failed, exception = failed } do
        if value > 0 then
          table.insert(data, group(value, { ["$metadata.service"] = it[1], ["$workers.outcome"] = outcome }))
          local key = it[1] .. " " .. outcome
          sums[key] = sums[key] or group(0, { ["$metadata.service"] = it[1], ["$workers.outcome"] = outcome })
          sums[key].value, sums[key].count = sums[key].value + value, sums[key].count + value
        end
      end
    end
    table.insert(series, { time = os.date("!%Y-%m-%dT%H:%M:%SZ", math.floor(at + 1)), data = data })
  end
  local aggregates = {}
  for _, sum in pairs(sums) do table.insert(aggregates, sum) end
  return { alias = "requests", calculation = "count", aggregates = aggregates, series = series }
end

function made_up_occurrences(id, now)
  local facts = ({
    i1 = { "checkout", "TypeError", "Cannot read properties of undefined (reading 'total')", "POST", "/basket/discount", 500,
      "    at addDiscount (src/discount.ts:41:23)\n    at handle (src/index.ts:88:14)\n    at async fetch (src/index.ts:17:12)",
      { "basket 7f3a has 0 items", "discount SUMMER10 is good until 31 Dec" } },
    i2 = { "shop-api", "D1_ERROR", "too many SQL variables at offset 612", "GET", "/products", 500,
      "    at findProducts (src/products.ts:112:9)\n    at async fetch (src/index.ts:31:20)", { "asked for 140 products" } },
    i3 = { "checkout", "Error", "payment provider timed out after 10000 ms", "POST", "/pay", 504,
      "    at pay (src/pay.ts:64:11)", { "attempt 3 of 3" } },
  })[id]
  local trail = pick(facts[8], 9, function(text) return { type = "log", level = "log", message = text, timestamp = now } end)
  return { {
    id = id .. "-1", timestamp = now - 180000, trail = trail,
    error = { name = facts[2], message = facts[3], handled = false, mechanism = "exception", signature = facts[2],
      stack = facts[2] .. ": " .. facts[3] .. "\n" .. facts[7] },
    invocation = { id = "r1", traceId = "t1", type = "fetch", method = facts[4], path = facts[5], statusCode = facts[6] },
    worker = { scriptName = facts[1], scriptTags = {}, executionModel = "stateless" },
  } }
end

function made_up_logs(body, now)
  local worker = body.parameters.filters[1].value
  local lines = {
    { "info", "GET /basket/7f3a" }, { "error", "TypeError: Cannot read properties of undefined (reading 'total')" },
    { "log", "basket 7f3a has 0 items" }, { "info", "POST /basket/discount" }, { "warn", "slow answer of the payment provider: 2310 ms" },
    { "info", "POST /pay" }, { "log", "paid order 20931" }, { "info", "GET /basket/11c0" },
  }
  local words = ((body.parameters.needle or {}).value or ""):lower()
  local events = {}
  for i, line in ipairs(lines) do
    local is_error = line[1] == "error"
    if (is_error or not body.parameters.filters[2]) and line[2]:lower():find(words, 1, true) then
      table.insert(events, { dataset = "cloudflare-workers", timestamp = now - i * 47000, source = line[2],
        ["$metadata"] = { id = "e" .. i, service = worker, level = line[1], message = line[2], error = is_error and line[2] or nil } })
    end
  end
  return events
end

---------------------------------------------------------------------------------------------------
-- Small helpers
---------------------------------------------------------------------------------------------------

function pick(list, most, change)
  local new = {}
  for i, it in ipairs(list or {}) do
    if i > most then break end
    new[i] = change(it)
  end
  return new
end

function find(list, field, value)
  for _, it in ipairs(list) do
    if it[field] == value then return it end
  end
end

function zeros(count)
  local list = {}
  for i = 1, count do list[i] = 0 end
  return list
end

function trim(text) return (text:gsub("^%s+", ""):gsub("%s+$", "")) end

-- Not in the middle of a letter.
function short(text, most)
  text = tostring(text or "")
  local stop = utf8.len(text) and utf8.offset(text, most + 1) or most + 1
  return stop and stop <= #text and text:sub(1, stop - 1) .. "…" or text
end

-- Cloudflare gives some times in milliseconds.
function seconds(time)
  if not time then return nil end
  return math.floor(time > 1e11 and time / 1000 or time)
end

-- From `2026-12-27T18:00:00Z`, which is in UTC. `os.time` would take it for the time of this computer.
function time_of(text)
  if type(text) == "number" then return seconds(text) end
  local y, mo, d, h, mi, s = tostring(text):match("(%d+)-(%d+)-(%d+)[T ](%d+):(%d+):?(%d*)")
  if not y then return tonumber(text) and seconds(tonumber(text)) end
  y, mo = tonumber(y), tonumber(mo)
  if mo <= 2 then y, mo = y - 1, mo + 12 end
  local days = 365 * y + y // 4 - y // 100 + y // 400 + (153 * (mo - 3) + 2) // 5 + tonumber(d) - 719469
  return days * 86400 + h * 3600 + mi * 60 + (tonumber(s) or 0) // 1
end

function ago(time)
  if not time then return "" end
  local gone = math.max(0, os.time() - time)
  if gone < 3600 then return gone // 60 .. " min ago" end
  if gone < 48 * 3600 then return gone // 3600 .. " h ago" end
  return gone // 86400 .. " days ago"
end

-- 950, 12.4 k, 3.1 M
function count_text(count)
  if not count then return "–" end
  for _, unit in ipairs { { 1e9, " G" }, { 1e6, " M" }, { 1e4, " k" } } do
    if count >= unit[1] then
      local size = unit[1] == 1e4 and 1e3 or unit[1]
      return ("%.1f"):format(count / size):gsub("%.0$", "") .. unit[2]
    end
  end
  return ("%d"):format(math.floor(count + 0.5))
end

function size_text(bytes)
  if not bytes then return "–" end
  for _, unit in ipairs { { 1e12, " TB" }, { 1e9, " GB" }, { 1e6, " MB" }, { 1e3, " KB" } } do
    if bytes >= unit[1] then return ("%.1f"):format(bytes / unit[1]):gsub("%.0$", "") .. unit[2] end
  end
  return ("%d B"):format(math.floor(bytes))
end

function ms_text(ms)
  if not ms then return "–" end
  if ms >= 1000 then return ("%.1f s"):format(ms / 1000) end
  return ("%d ms"):format(math.floor(ms + 0.5))
end

function share_text(part, whole)
  if whole == 0 or part == 0 then return "0 %" end
  local share = 100 * part / whole
  return share < 0.1 and "< 0.1 %" or ("%.1f %%"):format(share)
end

---------------------------------------------------------------------------------------------------
-- What the person sees
---------------------------------------------------------------------------------------------------

function view(m, name)
  if name == "status" then return Window("Cloud Status", { part_view(m) }) end
  if m.account == "" then return Window("Cloud Status", { w = 520, welcome(m) }) end
  local pages = { overview, workers_page, errors_page, storage_page }
  local errors = #m.issues > 0 and ("Errors (%d)"):format(#m.issues) or "Errors"
  return Window("Cloud Status", {
    w = 860, h = 600,
    header(m),
    Tabs { id = "page", labels = { "Overview", "Workers", errors, "Storage" }, selected_index = m.page,
      pages[m.page](m) },
  })
end

---------------------------------------------------------------------------------------------------
-- What another window shows of it
---------------------------------------------------------------------------------------------------

function part_view(m)
  if m.account == "" then
    return Column { gap = 8,
      part_header(m, "Cloud Status"),
      m.problems.accounts and Text(short(m.problems.accounts, 300), "error"),
      Text("It shows your Workers when Cloudflare is connected in Settings, on the page Connections.", "dim"),
      Row { Button { id = "connect", label = #m.queue > 0 and "Asking Cloudflare…" or "Show my account" } },
    }
  end
  local issue = m.issue and find(m.issues, "id", m.issue)
  if issue then return Column { gap = 8, part_header(m, issue.worker, true), issue_view(m, issue) } end
  local worker = m.worker and find(m.workers, "name", m.worker)
  local title = worker and worker.name or m.accounts[1] and find_index(m.accounts, m.account).name
  local content = worker and part_worker(m, worker) or part_all(m)
  return Column { gap = 8, part_header(m, title, worker and m.part == ""),
    problems(m, { "workers", "traffic", "speed", "issues" }), content }
end

function part_header(m, title, has_back)
  return Row {
    has_back and Button { id = "back", icon = "back", tip = "Back" },
    Text(title, "strong"),
    Text { state_text(m), style = "dim", align = "right" },
    Button { id = "reload", icon = "reload", tip = "Load again" },
  }
end

function part_worker(m, worker)
  local traffic, speed = traffic_of(m, worker.name), m.speed[worker.name] or {}
  return Column { gap = 8,
    Text(deployed_text(m, worker), "dim"),
    part_tiles(m, traffic, speed.slow),
    charts(m, traffic),
    part_errors(m),
  }
end

function part_all(m)
  local names, notes = {}, {}
  for i, worker in ipairs(sorted_workers(m)) do
    local traffic = m.traffic[worker.name]
    names[i] = worker.name
    notes[i] = traffic and count_text(traffic.requests) .. ", " .. share_text(traffic.failed, traffic.requests) .. " failed"
      or worker.has_logs and "0" or "logs are off"
  end
  local is_missing = m.part ~= "" and m.loaded.workers and not m.worker
  return Column { gap = 8,
    is_missing and Text(("This account has no Worker called %s."):format(short(m.part, 60)), "error"),
    not is_missing and part_tiles(m, totals(m), nil),
    not is_missing and part_errors(m),
    Text("Workers", "strong"),
    #names > 0 and List { id = "workers", items = names, notes = notes }
      or Text(m.loaded.workers and "This account has no Workers." or "Not loaded yet.", "dim"),
  }
end

function part_tiles(m, traffic, slow)
  local range, is_there = ranges[m.range].name, m.loaded.traffic
  return Grid { cols = slow and 3 or 2,
    tile("Requests", is_there and count_text(traffic.requests) or "–", range),
    tile("Failed", is_there and count_text(traffic.failed) or "–", share_text(traffic.failed, traffic.requests)),
    slow and tile("Slowest 1 %", ms_text(slow), "or longer"),
  }
end

function part_issues(m)
  local list = {}
  for _, issue in ipairs(m.issues) do
    if #list < 5 and (not m.worker or issue.worker == m.worker) then table.insert(list, issue) end
  end
  return list
end

function part_errors(m)
  local titles, notes = {}, {}
  for i, issue in ipairs(part_issues(m)) do
    titles[i] = (m.worker and "" or issue.worker .. ": ") .. issue.title
    notes[i] = ago(issue.last)
  end
  return Column { gap = 4,
    Text("Open errors", "strong"),
    #titles > 0 and List { id = "part_issues", items = titles, notes = notes }
      or Text(m.loaded.issues and "Cloudflare knows of no open errors here." or "Not loaded yet.", "dim"),
  }
end

---------------------------------------------------------------------------------------------------
-- The window of the app
---------------------------------------------------------------------------------------------------

function welcome(m)
  local is_busy = #m.queue > 0
  return Column {
    gap = 12,
    Text("Your Cloudflare account at a glance", "heading"),
    Text("Requests, errors, logs, databases and storage of your Workers. The app only reads, and it never sees your key."),
    m.problems.accounts and Text(m.problems.accounts, "error"),
    Text("Before the first time, connect Cloudflare in Settings, on the page Connections. SalmOS then asks you once, "
      .. "and shows a list of all that this app reads.", "dim"),
    Row {
      Button { id = "connect", label = is_busy and "Asking Cloudflare…" or "Show my account", kind = "primary" },
      Button { id = "made_up", label = "Look around with made-up data" },
    },
  }
end

function state_text(m)
  if m.made_up then return "Made-up data" end
  if #m.queue > 0 then return "Loading…" end
  return m.updated and "Updated " .. os.date("%H:%M", m.updated) or "Not loaded yet"
end

function header(m)
  local names = pick(m.accounts, 50, function(it) return it.name end)
  local _, place = find_index(m.accounts, m.account)
  return Row {
    #names > 1 and Select { id = "account", options = names, selected_index = place }
      or Text(names[1] or "", "strong"),
    Select { id = "range", options = pick(ranges, 9, name_of), selected_index = m.range },
    not m.made_up and Select { id = "every", options = pick(pauses, 9, name_of), selected_index = m.every },
    Text { state_text(m), style = "dim", align = "right" },
    m.made_up and Button { id = "connect", label = "Show my account" },
    Button { id = "reload", icon = "reload", tip = "Load again" },
  }
end

function name_of(it) return it.name end

function find_index(list, id)
  for i, it in ipairs(list) do
    if it.id == id then return it, i end
  end
  return nil, 1
end

-- The problems of some sources, each in words.
function problems(m, names)
  local list = {}
  for _, name in ipairs(names) do
    if m.problems[name] then table.insert(list, Text(short(m.problems[name], 300), "error")) end
  end
  if m.problems.traffic or m.problems.logs then
    table.insert(list, Text("Cloudflare counts requests and shows logs only for a key that may edit Workers Observability.", "dim"))
  end
  return #list > 0 and Column { gap = 4, list }
end

function tile(label, value, note)
  return Group("", { Column { gap = 2, Text(label, "dim"), Text(value, "heading"), Text(note, "dim") } })
end

-- Everything of all Workers together.
function totals(m)
  local bars = ranges[m.range].bars
  local all = { requests = 0, failed = 0, bars = zeros(bars), failed_bars = zeros(bars) }
  for _, traffic in pairs(m.traffic) do
    all.requests, all.failed = all.requests + traffic.requests, all.failed + traffic.failed
    for i = 1, bars do
      all.bars[i] = all.bars[i] + (traffic.bars[i] or 0)
      all.failed_bars[i] = all.failed_bars[i] + (traffic.failed_bars[i] or 0)
    end
  end
  return all
end

function charts(m, traffic)
  local range = ranges[m.range]
  local stop = m.asked_until or os.time()
  local labels = {}
  for i = 0, 4 do labels[i + 1] = os.date(range.clock, stop - range.seconds + i * range.seconds // 4) end
  return Row {
    Column { gap = 4, Text("Requests", "strong"), Chart { kind = "line", values = traffic.bars, labels = labels } },
    Column { gap = 4, Text("Failed requests", "strong"),
      Chart { kind = "line", values = traffic.failed_bars, labels = labels, max = math.max(5, table.unpack(traffic.failed_bars)) } },
  }
end

-- The one with the most requests first.
function sorted_workers(m)
  local list = {}
  for i, worker in ipairs(m.workers) do list[i] = worker end
  local function requests(worker) return (m.traffic[worker.name] or {}).requests or 0 end
  table.sort(list, function(a, b)
    if requests(a) ~= requests(b) then return requests(a) > requests(b) end
    return a.name < b.name
  end)
  return list
end

function overview(m)
  local all, slowest = totals(m), nil
  for name, speed in pairs(m.speed) do
    if speed.slow and (not slowest or speed.slow > m.speed[slowest].slow) then slowest = name end
  end
  local times = 0
  for _, issue in ipairs(m.issues) do times = times + issue.count end
  local titles, notes = {}, {}
  for i = 1, math.min(5, #m.issues) do
    titles[i] = m.issues[i].worker .. ": " .. m.issues[i].title
    notes[i] = ago(m.issues[i].last)
  end
  return Column {
    gap = 12,
    problems(m, { "workers", "traffic", "speed", "issues" }),
    Grid { cols = 4,
      tile("Requests", m.loaded.traffic and count_text(all.requests) or "–", #m.workers .. " Workers"),
      tile("Failed", m.loaded.traffic and count_text(all.failed) or "–", share_text(all.failed, all.requests)),
      tile("Slowest 1 %", slowest and ms_text(m.speed[slowest].slow) or "–", slowest or "no data"),
      tile("Open errors", m.loaded.issues and tostring(#m.issues) or "–", count_text(times) .. " times"),
    },
    charts(m, all),
    Text("Needs attention", "strong"),
    #titles > 0 and List { id = "newest", items = titles, notes = notes }
      or Text(m.loaded.issues and "Cloudflare knows of no open errors." or "Not loaded yet.", "dim"),
  }
end

function workers_page(m)
  local worker = m.worker and find(m.workers, "name", m.worker)
  if worker then return worker_page(m, worker) end
  local rows = {}
  for i, it in ipairs(sorted_workers(m)) do
    local traffic, speed = m.traffic[it.name], m.speed[it.name] or {}
    rows[i] = {
      it.name,
      traffic and count_text(traffic.requests) or it.has_logs and "0" or "logs are off",
      traffic and share_text(traffic.failed, traffic.requests) or "–",
      ms_text(speed.usual), ms_text(speed.slow), ago(it.deployed),
    }
  end
  return Column {
    gap = 8,
    problems(m, { "workers", "traffic", "speed" }),
    #rows == 0 and Text(m.loaded.workers and "This account has no Workers." or "Not loaded yet.", "dim")
      or Table { id = "workers", headers = { "Worker", "Requests", "Failed", "Usual time", "Slowest 1 %", "Deployed" }, rows = rows },
    Text("Requests are counted from the logs, so a Worker needs Workers Logs switched on.", "dim"),
  }
end

function traffic_of(m, name)
  local bars = ranges[m.range].bars
  return m.traffic[name] or { requests = 0, failed = 0, bars = zeros(bars), failed_bars = zeros(bars) }
end

function deployed_text(m, worker)
  local last = m.deployments[1]
  if not last then return "Deployed " .. ago(worker.deployed) end
  return ("Deployed %s by %s%s"):format(ago(last.at), last.by, last.text ~= "" and ": " .. last.text or "")
end

function worker_page(m, worker)
  local traffic = traffic_of(m, worker.name)
  local rows = {}
  for i, line in ipairs(m.logs) do
    rows[i] = { os.date("%d %b %H:%M:%S", line.at), line.level, line.text }
  end
  return Column {
    gap = 8,
    Row {
      Button { id = "back", icon = "back", tip = "All Workers" },
      Text(worker.name, "heading"),
      Text { ("%s requests, %s failed"):format(count_text(traffic.requests), share_text(traffic.failed, traffic.requests)),
        style = "dim", align = "right" },
    },
    Text(deployed_text(m, worker), "dim"),
    problems(m, { "deployments", "logs" }),
    charts(m, traffic),
    Row {
      Input { id = "search", value = m.search, placeholder = "Search the logs and press Enter" },
      Checkbox { id = "only_errors", label = "Only errors", checked = m.only_errors },
    },
    #rows > 0 and Table { id = "log", headers = { "Time", "Level", "Message" }, rows = rows }
      or Text(not worker.has_logs and "Workers Logs are switched off for this Worker."
        or m.loaded.logs and "Nothing in the logs for this." or "Not loaded yet.", "dim"),
  }
end

function errors_page(m)
  if #m.issues == 0 then
    return Column { gap = 8, problems(m, { "issues" }),
      Text(m.loaded.issues and "Cloudflare knows of no open errors." or "Not loaded yet.", "dim") }
  end
  local titles, notes, selected = {}, {}, nil
  for i, issue in ipairs(m.issues) do
    titles[i], notes[i] = issue.title, count_text(issue.count)
    if issue.id == m.issue then selected = i end
  end
  return Column {
    problems(m, { "issues", "occurrences" }),
    SplitPane { ratio = 0.4,
      List { id = "issues", items = titles, notes = notes, selected_index = selected },
      selected and issue_view(m, m.issues[selected]) or Text("Choose an error to see where it happened.", "dim"),
    },
  }
end

function issue_view(m, issue)
  local last = m.occurrences[1]
  local parts = {
    Text(issue.title, "strong"),
    Text(("%s, %s times, last %s, first %s"):format(issue.worker, count_text(issue.count), ago(issue.last), ago(issue.first)), "dim"),
    Row {
      Button { id = "ask", label = "Ask the agent about it", icon = "agent" },
      Button { id = "open_worker:" .. issue.worker, label = "Open the Worker" },
    },
  }
  if last then
    local where = last.where .. (last.status and " answered " .. last.status or "")
    if where ~= "" then table.insert(parts, Text(where)) end
    table.insert(parts, Text(last.stack ~= "" and last.stack or last.name .. ": " .. last.message, "mono"))
    local place = place_in(last)
    -- SalmOS 0.4.0 can't open a file in another app.
    if place and cmd.open then
      table.insert(parts, Row {
        Input { id = "folder", value = m.folders[issue.worker] or "", placeholder = "Folder with the code of " .. issue.worker },
        Button { id = "open_code", label = ("Open line %d in Code"):format(place.line) },
      })
    end
    if #last.trail > 0 then
      table.insert(parts, Text("In the log before it", "strong"))
      table.insert(parts, Text(table.concat(last.trail, "\n"), "mono"))
    end
  elseif not m.loaded.occurrences then
    table.insert(parts, Text("Loading…", "dim"))
  end
  return Scroll("issue", { Column { gap = 8, parts } })
end

function storage_page(m)
  local databases, queries, buckets = {}, {}, {}
  for i, it in ipairs(m.databases) do
    local usage = m.usage[it.id] or {}
    databases[i] = { it.name, size_text(it.size), count_text(usage.queries or 0), count_text(usage.read or 0), count_text(usage.written or 0) }
  end
  for i, it in ipairs(m.queries) do
    local database = find(m.databases, "id", it.database)
    queries[i] = { it.text, database and database.name or "–", count_text(it.times), count_text(it.read), ms_text(it.ms) }
  end
  for i, it in ipairs(m.buckets) do buckets[i] = { it.name, it.place or "–", ago(it.made) } end
  local stored = m.stored and ("%s in %s files"):format(size_text(m.stored.bytes), count_text(m.stored.objects))
  local function part(names, headers, id, rows, empty)
    return #rows > 0 and Table { id = id, headers = headers, rows = rows }
      or Text(m.loaded[names[1]] and empty or "Not loaded yet.", "dim")
  end
  return Scroll("storage", { Column {
    gap = 10,
    problems(m, { "databases", "usage", "queries", "buckets", "stored" }),
    Text("Databases (D1)", "strong"),
    part({ "databases" }, { "Database", "Size", "Queries", "Rows read", "Rows written" }, "databases", databases, "No databases."),
    Text("Queries that read the most", "strong"),
    part({ "queries" }, { "Query", "Database", "Times", "Rows read", "Time" }, "queries", queries, "No queries in this time."),
    Row { Text("Buckets (R2)", "strong"), Text { stored or "", style = "dim", align = "right" } },
    part({ "buckets" }, { "Bucket", "Place", "Made" }, "buckets", buckets, "No buckets."),
  } })
end
