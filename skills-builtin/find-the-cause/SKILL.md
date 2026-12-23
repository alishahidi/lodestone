---
name: find-the-cause
description: Use it when something fails and the reason is not clear, such as a bug, a failing test or an error that comes back.
---

# Find the cause before you change anything

1. **See it fail.** Run the smallest thing that shows it, and read the whole message, also the first error and not only the last. When
   you cannot make it fail, say so: a guess is no fix.
2. **Make it small.** One test, one input, one file. Note what still fails and what does not.
3. **Find where it goes wrong.** Follow the wrong value back to the place where it is still right. Look at what changed last there
   (`git log -p <file>`). Print or test what you believe, one thing at a time.
4. **Say the cause in one sentence:** "X happens, because Y". When the sentence has a "maybe", go back to 3.
5. **Write a test that fails for this reason.** See it fail.
6. **Correct the cause, not the place where it shows.** No wider `catch`, no retry, no longer wait, and no weaker test, unless that is
   really the cause.
7. See the test pass, and then the others. Look for the same mistake in similar places.

After three corrections that did not help, stop. The idea of how it works is wrong: read the code again from the start, and write
down what you know for sure.
