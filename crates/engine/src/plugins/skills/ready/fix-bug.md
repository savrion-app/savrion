---
name: fix-bug
description: Finds the cause of one bug and repairs only that, with proof before and after. Use when something doesn't work, gives an error, or does something else than it should.
---

# Find and fix one bug

The aim is one cause and the smallest repair. No other improvements on the way.

1. **Say what is wrong** in one sentence: what happens, and what should happen. Ask only if you can't find that out yourself.
2. **Make it happen.** Run the thing, or write a small test that fails because of this bug. If you can't make it happen, say so before you change anything, and tell what you would need.
3. **Find the cause.** Write down two or three possible causes. For each one, look for something that would prove it wrong. Read the real error and the real values. Don't guess from the name of a function.
4. **Name the cause** in one sentence with the file and the line. "It works after this change" is not a cause.
5. **Repair it** in the smallest way that takes the cause away. Don't hide the error, don't loosen a test, and don't rename or reorder things nearby.
6. **Prove it.** Do step 2 again and see it work. Then run the tests that are close to it.
7. **Look for the same mistake** in other places. Report those, and leave them until the user says yes.

After two repairs that didn't help, take both back and start again at step 3. Your idea of the cause is wrong.

Tell the user at the end: what was wrong, what you changed, how you know that it works, and what you didn't test.
