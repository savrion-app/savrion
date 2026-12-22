---
name: review-changes
description: Reviews changes in code before they are kept or merged, and reports only problems that are real. Use when the user asks to review, check or look over changes, a branch or a pull request.
---

# Review changes

Only read. Don't change any file during the review.

1. **Know what was asked.** Read the request, the issue or the description. If there is none, say in one sentence what you think the change is for.
2. **See all of it.** Look at the whole difference, also new files that aren't in Git yet. For each changed function, look at who uses it.
3. **Look for these, in this order:**
   - It doesn't do what was asked, or only half.
   - It breaks something that worked: other callers, old saved data, empty or very large input, two things at the same time.
   - It can lose or leak something: files, passwords, access of others.
   - An error that is swallowed, so that nobody ever hears of it.
   - A test that would also pass if the change was wrong.
4. **Check each find.** Try to prove yourself wrong. Follow the code with real values until it goes wrong, or run it. Throw away what you can't show.

Report at most ten, the worst first. For each one: the file and line, what goes wrong and when, and the smallest repair. Say apart which ones must be repaired first, and which ones are a choice.

Leave out taste, names and layout, unless the project has a written rule for it. If you find nothing, say that, and name what you looked at and what you couldn't test.
