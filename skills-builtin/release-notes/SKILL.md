---
name: release-notes
description: Use it to write release notes or a changelog from commits and finished tasks, for the people who use the product.
---

# Write release notes

1. Find the range: the last tag or release, until now. `git log <last>..HEAD` lists it. Read the changes where a title is not clear.
2. Follow the file that is there, such as `CHANGELOG.md`: its order, its headings and its language. Add to it, and do not rewrite old parts.
3. Keep what a user notices. Leave out inner work, unless it changes speed, size or safety.
4. Write each line for the person who uses it: what they can do now, or what no longer goes wrong.
   - "Invoices can be exported as PDF." and not "Add PdfExporter".
   - "Amounts over 1,000 are no longer rounded." and not "Fix bug in formatter".
5. Put first what needs action: something that breaks, a setting that moved, a step for the update. Say exactly what to do.
6. Several commits for one thing are one line. Something that was added and taken out again is no line.

Do not promise what is not in the range, and do not invent numbers. When you are not sure what a change does for users, list it at the
end as a question.
