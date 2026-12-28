---
name: weekly-report
description: Writes a short report about a week of work from the person's notes, finished tasks and files. Use it when the person asks for a weekly report, a status update or a summary of their week.
metadata:
  version: "1.0"
  author: daniprol
---
1. Find out which week it is about. Without another word it is the last seven days.
2. Collect what happened, in this order, and stop when you have enough: the finished tasks in the app To-do if it is open, notes and documents of these days in the SalmOS folder, and commits if the folder is a Git repository (`git log --since="7 days ago" --oneline`).
3. If `reports/` has earlier reports, read the last one. Keep its form and language, and check what it announced for this week.
4. Write `reports/<year>-<month>-<day>.md`:

```markdown
# Week of <first day> to <last day>

<One sentence that somebody could repeat in a corridor.>

## Done
- <result, not activity>: <why it matters>

## Next
- <what> 

## Stuck
- <what>, needs <what from whom>
```

- At most five points in each part, the most important first. Several small things are one point.
- Write results: "Customers can pay by card" and not "Worked on payments".
- Only what you found. If there is hardly anything about these days, say so and ask what else happened, and don't fill the page.
- End with where the report is, and what you were not sure about.
