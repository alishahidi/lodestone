Decide how big this request is for the project in the current folder. Do not solve it and do not change anything.

<request>
{{request}}
</request>

Sizes:

- `small`: one task that one fresh session can finish, such as a fix or one small addition.
- `medium`: 3 to 8 tasks, and it is clear what to build.
- `large`: several milestones, or choices about the product or the architecture that must be made first.

Look at the project only as far as the size depends on it: its layout, and the few files the request touches. When you
are between two sizes, take the smaller one.

Give reasons a person can check, such as the parts of the project that must change. Each reason is one plain sentence of
at most 12 words, without Markdown: "Needs a schema change and a new module". Estimate the tokens for the whole
request at each size, counting everything a session reads and writes. Every task is a new session, and a session has
used about 20,000 tokens before it reads its first file. A bigger size never costs less.
