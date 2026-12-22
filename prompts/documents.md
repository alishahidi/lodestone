Write the three documents that guide the work on this request, for the project in the current folder. Do not build
anything and do not change anything: give the documents as your answer.

<request>
{{request}}
</request>

What was asked about it, and the answers:

<answers>
{{answers}}
</answers>

The documents as they are now:

<documents>
{{documents}}
</documents>

Read the project first: its documentation, its layout, and the code the request touches. Write what is true for this
project, not general advice.

- `rules`: what every task must follow. The stack, the conventions the code already has, the exact commands that build
  and test it, what is forbidden, and what must be tested. At most 600 words.
- `prd`: what this request must achieve, for the person who made it, in plain words. Its title names the result. Use the
  sections "Goal", "In scope", "Out of scope" and "Done when". At most 500 words.
- `architecture`: the parts of the project that matter here, the data, the contracts others use, and what this request
  changes in them. At most 500 words.

Each document is Markdown and starts with one title line: "# Rules". Use short sections and lists.

A person may have edited the documents above. Keep their rules, decisions and wording wherever these still hold. The
`prd` is about this request only, so replace one that is about another request.

Follow every answer. Where an answer is a default, the person did not choose it: name it in the `prd` as an assumption.
