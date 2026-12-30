# Cloud Status

What your [Cloudflare](https://www.cloudflare.com) account does now, and what goes wrong there. It is not made by Cloudflare.

![The overview with requests, failures, the slowest Worker and the open errors](picture.png)

- **One look is enough.** Requests, failures, the slowest Worker and the errors that need you, for the last hour, day or week.
- **From an error to its place.** See which request failed, where in the code, and what was in the log before it. One button gives all of that to
  the agent of SalmOS. Another one opens the file at that line in the app Code, when the code is in your SalmOS folder: write once where.
- **Each Worker by itself.** Its last deployments, its charts, and its logs with a search.
- **Databases and storage.** The size of each D1 database, the queries that read the most, and what R2 holds.
- **It tells you.** It looks again every 5 minutes, and a notification says when there is an error that was not there before.
- **In your own windows.** Ask your agent for a window that shows a Worker beside your notes and tasks. Cloud Status runs in there, and the window
  around it gets nothing of your data. It needs a SalmOS after 0.7.0.

![A Worker, an error, and the same Worker in the theme Windows 95](pages.png)

You can look around without an account: press **Look around with made-up data**. The pictures here show that.

## Connect it

It needs SalmOS 0.5.0 or newer.

1. Connect Cloudflare in **Settings**, page **Connections**.
   [The guide](https://daniprol.github.io/SalmOS/get-started/connections/#cloudflare) says which rights the token needs.
2. Open Cloud Status and press **Show my account**.
3. SalmOS asks you once and lists all that the app reads. **Always allow** lasts until you take it back in the app drawer.

Requests are counted from the logs of your Workers. So a Worker without
[Workers Logs](https://developers.cloudflare.com/workers/observability/logs/workers-logs/) has none, and Cloudflare keeps them for at most seven days.

## What it can't do

It opens a file only when you press the button, and reads none itself. Without source maps, Cloudflare knows only the place in the bundled
file, and then Code can't open it.

It never sees your key, and it can change nothing at Cloudflare: SalmOS has no tool for that. What you give to the agent goes to the company of
your model, and logs can have in them what visitors sent.

## How it is made

All of it is in [app.lua](app.lua). Each kind of data is one entry in `sources`: the question to Cloudflare, and what to keep of the answer. A page
only says which of them it `wants`. The made-up data has the form of Cloudflare's answers and goes the same way, so what you see with it is the
real app.
