---
name: tidy-folder
description: Sorts a messy folder into a few clear subfolders and gives files useful names, without deleting anything. Use it when the person wants to tidy, sort or clean up a folder such as their downloads.
metadata:
  version: "1.1"
  author: daniprol
---
1. List the folder that the person names, with a tool or a command and not by clicking through a window. Don't go into folders that belong to a program or a project: those with `.git`, `package.json`, `Cargo.toml` or the like stay as they are.
2. Find out what each file is. Read every text file whose name doesn't say what it is and from when, such as `scan0012.txt` or `doc(1).md`, before you give it a folder or a name. Never guess what is inside: a file that you can't read stays where it is.
3. Think of three to seven subfolders that fit what is really there, by subject and not by type: `Taxes`, `Trip to Rome`, `Manuals`. Use folders that exist already, and the language of the names that are there.
4. Before you move anything, show the plan with `reply` and stop: each new folder with how many files and two examples, the files that get a new name, and those that seem to be there twice. Ask if that is fine.
5. After a yes, move the real files and not a copy of the folder, because the person has seen the plan. Do it exactly as in the plan, with as few commands as possible. Use a way that never overwrites, such as `mv -n`. Then list the folder once more: every file from before must still be there.

- Never delete a file, also no duplicate and nothing empty. List what could go, and leave it to the person.
- A new name says what and when: `2026-03 electricity bill.pdf`. Only rename what has no useful name.
- Leave what you can't place where it is, instead of making a folder `Other`.
- End with what moved where, and that Undo takes it back. If you did work on a copy, say first that nothing has moved until the person keeps the changes.
