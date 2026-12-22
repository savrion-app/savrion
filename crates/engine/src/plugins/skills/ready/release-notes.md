---
name: release-notes
description: Writes what is new in a version, in words that the people who use it understand. Use when the user asks for release notes, a changelog or a message about an update.
---

# Release notes

Readers want to know one thing: what is different for me?

1. **Find the beginning.** Take the last version from the tags or from the notes that are there. If you can't tell, ask from where to start.
2. **Read all changes** since then: the commits, and for each one that isn't clear, the change itself. A commit message can be wrong or too short.
3. **Leave out** what nobody notices: cleaning up, tests, packages without a visible effect.
4. **Put together** what belongs together. Five commits for one new button are one line.
5. **Write** in the form of the older notes if there are any. Otherwise use these three, and leave out an empty one:
   - **New:** what you can do now.
   - **Better:** what is faster, clearer or easier.
   - **Repaired:** what went wrong before, told as what people saw.

Each line begins with what the reader can do or will notice, and has no names of files or functions. If people have to do something, or if something works differently from before, put that at the very top.

Don't promise anything that isn't in the changes. Give apart, for the user only, the changes you left out and the ones you weren't sure about.
