---
name: meeting-notes
description: Turns rough notes of a meeting into decisions, tasks and open questions. Use it when the person has notes or a transcript of a meeting and wants to know what came out of it.
metadata:
  version: "1.1"
  author: daniprol
---
1. Take the text that the request is about: the selected text, the window in front, or the file that the person names. Read all of it before you write.
2. Write one Markdown file beside the notes, with the same name and `-summary` at the end, such as `notes/budget-summary.md`. Use this form, and leave out a part that has nothing in it:

```markdown
# <What the meeting was about>, <date>

<Two sentences: why they met and what came out of it. Then who was there, and when they meet again.>

## Decided
- <what>, because <why, if somebody said it>

## Tasks
- [ ] <what> | <who, or "nobody yet"> | <until when, or "no date">

## Open
- <question>, <who can answer it>
```

3. Look once more for what is easy to miss: "I can do that" is a task, "let's go with the first one" is a decision, and a question that nobody answered is open.

- Write in the language of the notes.
- Never guess who said something or a date. Write "before Friday" if the notes say so. An open question is one that the meeting left open, not one that you have about the notes.
- Don't put tasks into an app or send the summary to somebody, unless the person asks for it.
- End with one sentence for the person: how many decisions, tasks and open questions, and what has nobody yet.
