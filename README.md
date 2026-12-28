# Apps for SalmOS

Apps for [SalmOS](https://github.com/daniprol/salmos), the desktop where every window is live data. Each folder is one app. A Lua app
is one `app.lua`: a comment on top says how it works, and then come its model, what happens for each message, and what the person
sees, each part under a heading of its own. Its `tests.lua` shows what it does.

![Pulse on the SalmOS desktop, with a notification that it is time for a break](pulse/picture.png)

| App | What it does | What it may do | Made with |
| :-- | :-- | :-- | :-- |
| [DataQuery](dataquery) | Asks large CSV, Parquet and SQLite files, in SQL or through your agent | Read your files, and save answers as new ones | Rust |
| [Feeds](feeds) | Reads the news and blogs that you choose, and lets you decide what matters | Get data from websites that you add, ask your agent | Lua |
| [Pulse](pulse) | A focus timer that tells you when to rest, and shows what your day went into | Nothing outside of its window | Lua |
| [Cloud Status](cloud-status) | Your Cloudflare Workers, their errors and logs, databases and storage in one window | Read at Cloudflare, and when you press a button ask the agent or open a file in Code | Lua |

## Get one

In SalmOS, open the **App drawer**, write the address of the app into the field at the top and press Enter:

```text
daniprol/salmos-apps/pulse
```

SalmOS first shows the code and what the app may do, and you can try it with practice data before you keep it. When there is a new version, it
says so, and nothing changes without your yes.

The apps here need SalmOS 0.5.0 or newer. `salmos update` gets it.

## Skills

A skill tells your agent how something is done. Each is a folder with a `SKILL.md`, in the open format that other agents use too.

| Skill | What your agent does with it |
| :-- | :-- |
| [Meeting notes](skills/meeting-notes) | Turns rough notes into decisions, tasks and open questions |
| [Weekly report](skills/weekly-report) | Writes a short report about your week from your notes and finished tasks |
| [Tidy folder](skills/tidy-folder) | Sorts a messy folder, shows you the plan first, and deletes nothing |

Get one like an app, with its address, such as `daniprol/salmos-apps/skills/meeting-notes`, or with
`salmos skill add daniprol/salmos-apps/skills/meeting-notes`. They need a newer SalmOS than 0.5.0.

## How an app works

An app is three functions and one table. The table says what it is called and what it may use.

```lua
function init() end          -- the first model: all that the app knows
function update(m, msg) end  -- something happened: change the model, and ask SalmOS for things
function view(m) end         -- what the person sees for this model
```

It never draws, never opens a file by itself, and never waits. So SalmOS can undo every step, show the same window on another computer, and let an
agent read, use and change the app while it runs. Read
[the tutorial](https://daniprol.github.io/SalmOS/apps/tutorial/) to make one.

DataQuery is a compiled program with the same three functions. That is for work that would be too slow in Lua, or for code that exists already. SalmOS gives it no
more rights than any other app. [How that works](https://daniprol.github.io/SalmOS/apps/webassembly/).

## Add one

```bash
salmos app new my-app     # a folder with an app that works
salmos app check          # uses every widget of every app here, and runs their tests
```

1. The folder has the same name as the `id` in `salmos.json`, and needs nothing from outside of itself.
2. `may` has only what the app can't do without.
3. `tests.lua` tests what a person would miss. A test uses the app like a person, and waits hours in no time.
4. A new version gets a new `version` and a few words in `CHANGES.md`.
5. A `picture.png`, about 1600 by 1000, shows it in Agora, the place where people find apps.
6. Add a line to the table above.
7. A compiled app has its code in the same folder, with a `build.sh` that always makes the same program. The check builds it again and compares.

Every pull request checks all apps with the newest SalmOS. It also does the tasks in [evals](evals): what a person asks the agent for in these apps, with the
recorded answers of a model.

## License

[MIT](LICENSE)
