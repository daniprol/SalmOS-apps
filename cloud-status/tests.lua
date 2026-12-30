minute = 60 * 1000

-- What Cloudflare answers, in its own form: only what the app reads, and what it must not trip over.
function utc(hours_ago) return os.date("!%Y-%m-%dT%H:%M:%SZ", os.time() - hours_ago * 3600) end
function ms(minutes_ago) return (os.time() - minutes_ago * 60) * 1000 end
function sum(value, worker, outcome)
  local groups = { { key = "$metadata.service", value = worker } }
  if outcome then table.insert(groups, { key = "$workers.outcome", value = outcome }) end
  return { value = value, count = value, interval = 1, sampleInterval = 1, groups = groups }
end
function issue(id, worker, title, count, first)
  return { id = id, service = worker, title = title, count = count, status = "active", firstObserved = ms(first), lastObserved = ms(3),
    activity = {}, statusUpdated = ms(3), created = ms(3), updated = ms(3) }
end

requests = { alias = "requests", calculation = "count",
  aggregates = { sum(980, "checkout", "ok"), sum(20, "checkout", "exception"), sum(5, "checkout", "canceled"), sum(12000, "shop", "ok") },
  series = { { time = utc(2), data = { sum(20, "checkout", "exception") } } } }
usual = { alias = "usual", calculation = "median", series = {}, aggregates = { sum(80, "checkout"), sum(24, "shop") } }
slow = { alias = "slow", calculation = "p99", series = {}, aggregates = { sum(6400, "checkout"), sum(310, "shop") } }
lines = {
  { timestamp = ms(1), dataset = "cloudflare-workers", source = "paid order 20931",
    ["$metadata"] = { id = "e1", service = "checkout", level = "log", message = "paid order 20931" } },
  { timestamp = ms(2), dataset = "cloudflare-workers", source = {},
    ["$metadata"] = { id = "e2", service = "checkout", error = "TypeError: no total" } },
}

answers = {
  accounts_list = { { id = "a1", name = "Harbor Coffee" } },
  workers_list = {
    { id = "w1", name = "checkout", updated_on = utc(9), deployed_on = utc(9), observability = { enabled = true } },
    { id = "w2", name = "shop", updated_on = utc(90), observability = { logs = { enabled = true } } },
    { id = "w3", name = "old-page", updated_on = utc(9000), observability = { enabled = false } },
  },
  workers_deployments_list = { deployments = {
    { id = "d1", created_on = utc(9), source = "wrangler", strategy = "percentage", versions = {}, author_email = "ana@a.example",
      annotations = { ["workers/message"] = "Show the discount" } } } },
  -- The app asks this tool three questions. The test gives one answer that fits all of them.
  o11y_telemetry_query = { calculations = { requests, usual, slow }, events = { events = lines } },
  o11y_issues_list = { issue("i1", "checkout", "TypeError: no total", 318, 500), issue("i2", "shop", "D1_ERROR: too many", 86, 900) },
  o11y_issues_occurrences = { { id = "o1", timestamp = ms(3),
    error = { name = "TypeError", message = "no total", handled = false, mechanism = "exception", signature = "x",
      stack = "TypeError: no total\n    at addDiscount (src/discount.ts:41:23)" },
    invocation = { id = "r1", traceId = "t1", type = "fetch", method = "POST", path = "/basket", statusCode = 500 },
    trail = { { type = "log", level = "log", message = "basket 7f3a has 0 items", timestamp = ms(3) } },
    worker = { scriptName = "checkout", scriptTags = {}, executionModel = "stateless" } } },
  d1_list = { { uuid = "u1", name = "orders", file_size = 412e6, num_tables = 23, created_at = utc(9000), version = "production" } },
  d1_insights_databases = { { database_id = "u1", database_name = "orders", queries = 9400, rows_read = 1900000, rows_written = 2100 } },
  d1_insights_queries = { { database_id = "u1", query = "SELECT *\n  FROM orders", executions = 210, rows_read = 1500000,
    rows_returned = 1, rows_written = 0, avg_duration_ms = 46.2, total_duration_ms = 9702 } },
  r2_buckets_list = { buckets = { { name = "photos", location = "weur", creation_date = utc(9000) } } },
  r2_buckets_metrics_list = { standard = {
    published = { payloadSize = 61.3e9, metadataSize = 0, objects = 48210 }, uploaded = { payloadSize = 0, metadataSize = 0, objects = 0 } } },
}

function connect(app, without)
  for tool, result in pairs(answers) do
    if tool ~= without then app:answer_service("cloudflare." .. tool, { success = true, result = result }) end
  end
  app:send("connect")
end

test("the first look asks for the account and then for its Workers", function(app)
  assert(app:shows("page Connections"), app:tree())
  connect(app)
  assert(app:shows("Harbor Coffee") and app:shows("Updated"), app:tree())
  assert(app:shows("3 Workers") and app:shows("13 k") and app:shows("6.4 s") and app:shows("404 times"), app:tree())
  equals(app.model.traffic.checkout.failed, 20)
  equals(app.model.traffic.checkout.failed_bars[23], 20)
  equals(#app.model.queue, 0)
end)

test("without a connection it says what is wrong", function(app)
  app:send("connect")
  assert(app.error and app.model.problems.accounts, app:tree())
  assert(app:shows("Look around with made-up data"), app:tree())
end)

test("made-up data shows everything without an account, and never counts as one", function(app)
  app:send("made_up")
  assert(app:shows("Made-up data") and app:shows("Failed requests"), app:tree())
  for page = 1, 4 do app:send("page", { index = page }) end
  assert(app:shows("273.3 GB"), app:tree())
  app:reopen()
  assert(app:shows("Made-up data") and app:shows("Failed requests") and not app.error, app:tree())
  connect(app)
  equals(app.model.made_up, false)
  assert(app:shows("Updated"), app:tree())
end)

test("one thing that fails doesn't hide the others", function(app)
  connect(app, "o11y_issues_list")
  assert(app.error, "SalmOS shows it too")
  assert(app.model.problems.issues, app:tree())
  assert(app:shows("3 Workers"), app:tree())
  app:send("page", { index = 4 })
  assert(app:shows("orders") and app:shows("61.3 GB in 48.2 k files") and app:shows("SELECT * FROM orders"), app:tree())
end)

test("a Worker shows its deployments, its logs and only its errors", function(app)
  app:send("made_up")
  app:send("page", { index = 2 })
  app:send("workers", { index = 3 })
  equals(app.model.worker, "checkout")
  assert(app:shows("Show the discount in the basket") and app:shows("paid order 20931"), app:tree())
  app:send("only_errors", { checked = true })
  assert(app:shows("TypeError") and not app:shows("paid order 20931"), app:tree())
  app:send("only_errors", { checked = false })
  app:send("search", { value = "20931", submit = true })
  equals(#app.model.logs, 1)
  app:send("back")
  assert(app:shows("logs are off"), app:tree())
end)

test("an error shows where it happened and goes to the agent with all of that", function(app)
  connect(app)
  app:send("newest", { index = 1 })
  assert(app:shows("src/discount.ts:41") and app:shows("POST /basket answered 500") and app:shows("basket 7f3a has 0 items"), app:tree())
  app:answer_agent("The basket is empty.")
  app:send("ask")
  equals(app.error, nil)
end)

test("it looks again by itself, and says when there is a new error", function(app)
  connect(app)
  equals(app.notified, nil)
  local list = { issue("new", "images", "Error: no more memory", 1, -3), table.unpack(answers.o11y_issues_list) }
  app:answer_service("cloudflare.o11y_issues_list", { success = true, result = list })
  app:wait(5 * minute)
  equals(app.notified.title, "New error in images")
  equals(#app.model.issues, 3)
end)

test("it stops looking when the person wants that", function(app)
  connect(app)
  app:send("every", { index = 3 })
  local before = app.model.number
  app:wait(60 * minute)
  equals(app.model.number, before)
end)

test("tomorrow it opens with the same account", function(app)
  connect(app)
  app:send("range", { index = 3 })
  app:reopen()
  assert(app:shows("Harbor Coffee") and app:shows("Last 7 days"), app:tree())
end)

test("an error opens in Code, in the folder that the person wrote once", function(app)
  connect(app)
  app:send("newest", { index = 1 })
  assert(app:shows("Open line 41 in Code"), app:tree())
  app:send("folder", { value = "shop/" })
  equals(app.model.folders.checkout, "shop")
  app:send("open_code")
  equals(app.opened, { path = "shop/src/discount.ts", line = 41 })
  assert(app.error and app.error:find("not there"), app.error)
  app:reopen()
  equals(app.model.folders.checkout, "shop")
end)

test("another window shows one Worker, all of them, or says that there is none", function(app)
  connect(app)
  app:show_part("status", "Checkout")
  assert(app:shows("h ago by ana@a.example: Show the discount") and app:shows("TypeError: no total"), app:tree())
  assert(app:shows("Slowest 1 %") and not app:shows("D1_ERROR") and not app:shows("Storage"), app:tree())
  app:send("part_issues", { index = 1 })
  assert(app:shows("addDiscount"), app:tree())
  app:send("back")
  app:show_part("status", "")
  assert(app:shows("shop: D1_ERROR") and app:shows("old-page"), app:tree())
  app:send("workers", { index = 1 })
  assert(app:shows("Requests") and app:shows("D1_ERROR") and not app:shows("old-page"), app:tree())
  app:show_part("status", "nothing")
  assert(app:shows("no Worker called nothing") and not app.error, app:tree())
end)

test("another window asks for the account by itself, and says it when nothing is connected", function(app)
  app:show_part("status", "checkout")
  assert(app.error and app.model.problems.accounts and app:shows("Show my account"), app:tree())
  connect(app)
  equals(app.model.worker, "checkout")
  assert(app:shows("Slowest 1 %"), app:tree())
end)
