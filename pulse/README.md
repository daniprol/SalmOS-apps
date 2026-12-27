# Pulse

Work for 25 minutes, rest for 5, and after four rounds rest longer. Pulse keeps the time, tells you when it is over, and remembers what
you worked on.

![The timer, the last seven days, and the same timer in the theme Windows 95](pages.png)

- **You can forget it.** A notification says when a round is over, also while you use another program. The taskbar shows the time that is left.
- **It knows what your day went into.** Write what you work on, and see the time of each task today and in the last seven days. A click on a task
  goes on with it.
- **Your rhythm.** Choose the length of each part, how many rounds a set has, and a goal for the day. The next part can start by itself.
- **Nothing is lost.** A round that ends early counts with its minutes. When you close the window, the time stops, and it goes on where it was.
- **It asks for nothing.** No files, no network. The times stay on your computer.

An agent can use it too: ask for "start a round for the report".

## How it is made

All of it is in [app.lua](app.lua), and the [tests](tests.lua) run through a day of rounds in less than a second.

The model has no clock. It only knows when the round ends, and `view` counts from the time of the computer. So a late tick, a pause or a laptop that slept
can't make a round longer, and there is one thing less that could be wrong.
