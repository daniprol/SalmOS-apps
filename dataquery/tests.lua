-- What a person does with DataQuery. The files are in `samples`. Parquet and SQLite files are no texts, so
-- the tests in Rust have those.

function open(app, name)
  for index, path in ipairs(app.model.files) do
    if path == name then return app:send("file", { index = index }) end
  end
  error(name .. " is not in the list")
end

function rows(app)
  local lines = {}
  for i, row in ipairs(app.model.page.rows) do lines[i] = table.concat(row, " | ") end
  return lines
end

test("opens a file from the list", function(app)
  equals(app.model.files, { "ciudades.csv", "sales/trips.csv" })
  open(app, "sales/trips.csv")
  equals(app.model.sql, "SELECT * FROM trips")
  equals(#app.model.page.rows, 5)
  equals(app.model.page.rows[4], { "4", "2026-05-03 23:45", "Lisbon", "", "3", "Costa, Eva" })
  assert(app:shows("5 rows"))
end)

test("answers a question of an agent", function(app)
  app:send("open_file", { path = "sales/trips.csv" })
  app:send("ask", { sql = "SELECT city, count(*) AS trips, sum(fare) FROM trips GROUP BY city ORDER BY trips DESC, city" })
  equals(rows(app), { "Oslo | 2 | 55.75", "Rome | 2 | 20.75", "Lisbon | 1 | " })
  app:send("show_chart", { is_on = true })
  equals(app.model.side, "chart")
  assert(app:shows("sum(fare)"))
end)

test("a mistake in the question is said, and the rows stay", function(app)
  open(app, "sales/trips.csv")
  app:send("sql", { value = "SELECT town FROM trips" })
  app:send("run")
  assert(app:shows("no such column: town"))
  equals(#app.model.page.rows, 5)
  app:send("sql", { value = "SELECT city FROM trips LIMIT 1" })
  app:send("run")
  equals(rows(app), { "Rome" })
  equals(app.model.problem, "")
end)

test("asks two files together", function(app)
  open(app, "sales/trips.csv")
  app:send("add_file")
  open(app, "ciudades.csv")
  equals(#app.model.tables, 2)
  app:send("ask", { sql = [[SELECT "País", sum(fare) FROM trips JOIN ciudades ON city = Ciudad GROUP BY 1 ORDER BY 1]] })
  equals(rows(app), { "Italia | 20.75", "Noruega | 55.75" })
end)

test("shows what is in a column, and all of a row", function(app)
  open(app, "sales/trips.csv")
  app:send("field", { index = 5 }) -- the table is the first line
  equals(app.model.side.column.average, "19.125")
  assert(app:shows("1 (20.0%)"), app:tree())
  app:send("row", { index = 4 })
  assert(app:shows("Row 4"))
  app:send("close_side")
  equals(app.model.side, "nothing")
end)

test("saves an answer beside the file, and opens it", function(app)
  open(app, "sales/trips.csv")
  app:send("ask", { sql = "SELECT driver, count(*) AS trips FROM trips GROUP BY driver" })
  app:send("save")
  local path = app.model.saved
  assert(path:match("^sales/trips%-%d+%-%d+%-%d+%-%d+%.csv$"), path)
  equals(app:file(path), 'driver,trips\nAna,2\nBo,2\n"Costa, Eva",1\n')
  app:send("open_saved")
  equals(app.opened, { path = path })
end)

test("the question is still there tomorrow", function(app)
  open(app, "sales/trips.csv")
  app:send("ask", { sql = "SELECT max(fare) FROM trips" })
  app:reopen()
  equals(app.model.sql, "SELECT max(fare) FROM trips")
  equals(rows(app), { "31" })
  app:send("close_files")
  equals(app.model.paths, {})
  assert(app:shows("sales/trips.csv"))
end)

test("never changes a file", function(app)
  local before = app:file("sales/trips.csv")
  open(app, "sales/trips.csv")
  for _, sql in ipairs { "DELETE FROM trips", "UPDATE trips SET fare = 0", "DROP TABLE trips", "ATTACH 'new.db' AS new" } do
    app:send("ask", { sql = sql })
    assert(app.model.problem ~= "", sql)
  end
  equals(app:file("sales/trips.csv"), before)
  equals(app:file("new.db"), nil)
end)
