minutes = 60 * 1000
address = "https://blog.example/feed.xml"

rss = [=[<?xml version="1.0"?><rss version="2.0"><channel><title>A &amp; B</title><link>https://blog.example</link>
<item><title>Rust &lt;T&gt; explained</title><link>https://blog.example/1</link><guid>one</guid>
<pubDate>Tue, 10 Jun 2003 04:00:00 +0200</pubDate><dc:creator>Ana</dc:creator>
<description><![CDATA[<h2>Why</h2><p>It&#8217;s <b>fast</b> &amp; safe.</p><ul><li>One</li></ul><script>bad()</script>]]></description></item>
<item><title>Buy crypto now</title><link>https://blog.example/2</link><pubDate>Mon, 09 Jun 2003 04:00:00 GMT</pubDate>
<description>He said so</description></item>%s</channel></rss>]=]

function with(app, more)
  app:answer_fetch(address, (rss:gsub("%%s", function() return more or "" end)))
end

function add(app)
  with(app)
  app:send("add_feed", { value = "blog.example/feed.xml" })
end

test("adds a feed and reads an article", function(app)
  add(app)
  equals(app.model.feeds[1].name, "A & B")
  equals(#app.model.articles, 2)
  equals(app.model.articles[1].at, 1055210400)
  app:send("articles:1", { index = 1 })
  for _, text in ipairs { "Rust <T> explained", "Ana", "Why", "It’s fast & safe.", "• One" } do
    assert(app:shows(text), text .. "\n" .. app:tree())
  end
  assert(not app:shows("bad()"))
  equals(app.model.articles[1].read, true)
end)

test("everything is there tomorrow", function(app)
  add(app)
  app:send("articles:1", { index = 1 })
  app:send("star")
  app:reopen()
  equals(#app.model.articles, 2)
  equals(app.model.articles[1].star, true)
end)

test("finds the feed of a website, also when it moved", function(app)
  with(app)
  app:answer_moved("https://old.example", "https://blog.example/")
  app:answer_fetch("https://blog.example/", '<html><head><link rel="alternate" type="application/rss+xml" href="/feed.xml">')
  app:send("add_feed", { value = "old.example" })
  equals(app.model.feeds[1].address, address)
end)

test("reads Atom", function(app)
  app:answer_fetch(address, [[<feed xmlns="x"><title>Atom</title><link rel="self" href="https://blog.example/feed.xml"/>
    <entry><title type="html">&lt;b&gt;Hi&lt;/b&gt;</title><id>1</id><link rel="alternate" href="https://blog.example/a?b=1&amp;c=2"/>
    <author><name>Eva</name></author><updated>2003-12-13T18:30:02+01:00</updated><content type="html">&lt;p&gt;Text&lt;/p&gt;</content></entry></feed>]])
  app:send("add_feed", { value = address })
  local article = app.model.articles[1]
  equals(article.title, "Hi")
  equals(article.link, "https://blog.example/a?b=1&c=2")
  equals(article.by, "Eva")
  equals(article.at, 1071336602)
  equals(article.text, "Text")
end)

test("reads a feed in JSON", function(app)
  app:answer_fetch(address, { version = "https://jsonfeed.org/version/1.1", title = "J",
    items = { { id = "1", url = "https://blog.example/1", title = "One", content_text = "Text",
      date_published = "2003-12-13T18:30:02Z" } } })
  app:send("add_feed", { value = address })
  equals(app.model.articles[1].title, "One")
end)

test("what is no feed says so", function(app)
  app:answer_fetch("https://blog.example", "<html><body>Hello</body></html>")
  app:send("add_feed", { value = "blog.example" })
  assert(app:shows("There is no feed at this address"))
  app:send("add_feed", { value = "hello world" })
  assert(app:shows("That is no address of a website"))
  equals(#app.model.feeds, 0)
end)

test("words hide and highlight whole words", function(app)
  add(app)
  app:send("hide", { value = "crypto" })
  app:send("highlight", { value = "ai, rust" })
  app:send("place", { index = 2 })
  assert(app:shows("Rust <T>") and not app:shows("Buy crypto"), app:tree())
  assert(app:shows("1 hidden by your words"))
  app:send("place", { index = 3 })
  assert(app:shows("Rust <T>"))
  app:send("highlight", { value = "ai" })
  assert(not app:shows("Rust <T>"), "“said” is not “ai”")
end)

test("looks again by itself, and tells only about highlights", function(app)
  add(app)
  app:send("highlight", { value = "linux" })
  app:send("show_options")
  app:send("every", { index = 3 })
  with(app, "<item><title>Cats</title><guid>3</guid></item>")
  app:wait(31 * minutes)
  equals(#app.model.articles, 3)
  equals(app.notified, nil)
  with(app, "<item><title>Linux 8</title><guid>4</guid></item>")
  app:wait(31 * minutes)
  equals(app.notified.title, "A new article")
  equals(app.notified.text, "Linux 8")
end)

test("a feed that fails keeps its articles, and the others go on", function(app)
  app:answer_fetch("https://other.example/x", "<rss><channel><title>Other</title></channel></rss>")
  app:send("add_feed", { value = "https://other.example/x" })
  add(app)
  app:answer_fetch(address, "gone")
  app:answer_fetch("https://other.example/x", "<rss><channel><item><title>New</title></item></channel></rss>")
  app:send("refresh")
  equals(#app.model.articles, 3)
  equals(app.model.feeds[2].problem, "This is no feed any more")
  equals(app.model.now, nil)
end)

test("a timer does not follow a feed to another website, but the person does", function(app)
  add(app)
  app:answer_moved(address, "https://new.example/feed")
  app:answer_fetch("https://new.example/feed", (rss:gsub("%%s", "")))
  app:wait(61 * minutes)
  assert(app.model.feeds[1].problem:find("It moved to https://new.example/feed", 1, true))
  app:send("refresh")
  equals(app.model.feeds[1].address, "https://new.example/feed")
  equals(#app.model.articles, 2)
end)

test("gets the whole article", function(app)
  add(app)
  app:send("articles:1", { index = 1 })
  local body = ("Many words. "):rep(100)
  app:answer_fetch("https://blog.example/1", "<body><nav>Menu</nav><article><p>" .. body .. "</p></article></body>")
  app:send("whole")
  assert(app:shows("Many words.") and not app:shows("Menu"))
end)

test("the agent summarizes", function(app)
  local long = "<item><title>Long</title><guid>5</guid><description>" .. ("Many words. "):rep(60) .. "</description></item>"
  with(app, long)
  app:send("add_feed", { value = address })
  app:send("articles:1", { index = 1 })
  app:answer_agent("It has many words.")
  app:send("summarize")
  assert(app:shows("Summary by your agent") and app:shows("It has many words."), app:tree())
end)

test("removes a feed with its articles", function(app)
  add(app)
  app:send("remove")
  equals(#app.model.feeds, 0)
  equals(#app.model.articles, 0)
end)

test("articles with a star stay without their feed", function(app)
  add(app)
  app:send("articles:1", { index = 1 })
  app:send("star")
  app:send("place", { index = 5 })
  app:send("remove")
  equals(#app.model.articles, 1)
  app:reopen()
  app:send("place", { index = 4 })
  app:send("articles:star", { index = 1 })
  assert(app:shows("It’s fast & safe."), app:tree())
  assert(app:shows("A & B"), app:tree())
  -- Without the star it goes with the next click elsewhere.
  app:send("star")
  equals(#app.model.articles, 1)
  app:send("place", { index = 2 })
  equals(#app.model.articles, 0)
end)

test("a feed that comes back takes its articles with a star", function(app)
  add(app)
  app:send("articles:1", { index = 1 })
  app:send("star")
  app:send("place", { index = 5 })
  app:send("remove")
  add(app)
  equals(#app.model.articles, 2)
  equals(app.model.articles[1].star, true)
  equals(app.model.articles[1].feed, app.model.feeds[1].id)
end)

test("a hostile feed neither hangs nor grows for ever", function(app)
  local bad = ("<![CDATA["):rep(20000) .. ("<item><title"):rep(20000) .. ("&"):rep(50000)
  app:answer_fetch(address, "<rss><channel>" .. bad)
  app:send("add_feed", { value = address })
  equals(app.error, nil)
  local many = {}
  for i = 1, 400 do many[i] = "<item><title>T" .. i .. "</title><description>" .. ("&lt;p&gt;"):rep(100) .. "</description></item>" end
  app:answer_fetch(address, "<rss><channel>" .. table.concat(many) .. "</channel></rss>")
  app:send("add_feed", { value = address })
  equals(app.error, nil)
  equals(#app.model.articles, 50)
end)
