# Feeds

The blogs and newspapers that you choose, in one list and without anybody deciding for you what comes first.

![Feeds with three feeds, and an article that its highlights found](picture.png)

- **It starts with an address.** Write `blog.example`, and Feeds looks for the feed there. RSS, Atom and JSON feeds work.
- **You say what matters.** Highlight articles with some words, and hide those with others. A notification tells you about new highlights, about
  everything or about nothing.
- **Whole articles.** Many feeds have only the first lines. **Whole article** gets the rest from the website, as plain text.
- **Your agent can help.** **Summarize** makes three sentences of a long article, and only when you press it. You can also ask for "hide everything about
  crypto in Feeds" or "add the feed of nodejs.org".
- **Stars.** Feeds keeps the last 50 articles of each feed and 400 in all, and everything with a star for good, also after you remove its feed.
- **Keys.** The arrows go through the list. `S` is for a star, `U` for unread, `A` for all read and `R` to look for new articles.

## What it may do

It has no list of websites. **SalmOS asks you about each one that you add**, before anything is sent there. After **Always from this website**, Feeds
looks there for new articles by itself, every hour if you don't choose something else, while its window is open. The page of Feeds in the app drawer
lists your websites, and you can take each one away.

What a website sends is only ever shown as text: no pictures, no scripts, and nothing that tells somebody that you read it. For an agent,
the articles are not from you, so it asks before it does more with them.

## Limits

- Only `https`, and at most 1 MB for a feed or a page. Pages behind a login or made by a script have no text here.
- There is no import of a list of feeds (OPML) yet.
- It can't open an article in the Browser. Click on the address at the end of an article to copy it.

## How it is made

All of it is in [app.lua](app.lua), and the [tests](tests.lua) use feeds that are written in the test. It asks one website at a time, so an
answer or an error always belongs to the job in `now`. A website can send anything, so nothing in the reader goes over a text more
than once, and a test tries a feed that was made to stop it.

Feeds needs SalmOS 0.5.0 or newer.
