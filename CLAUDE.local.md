# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Approach

- Read existing files before writing. Don't re-read unless changed.
- Thorough in reasoning, concise in output.
- Skip files over 100KB unless required.
- No sycophantic openers or closing fluff.
- No emojis or em-dashes.
- Do not guess APIs, versions, flags, commit SHAs, or package names. Verify by reading code or docs before asserting.

## Output

Return code first. Explanation after, only if non-obvious.
No inline prose. Use comments sparingly - only where logic is unclear.
No boilerplate unless explicitly requested.

## Code Rules

Simplest working solution. No over-engineering.
No abstractions for single-use operations.
No speculative features or "you might also want..."
Read the file before modifying it. Never edit blind.
No docstrings or type annotations on code not being changed.
No error handling for scenarios that cannot happen.
Three similar lines is better than a premature abstraction.

## Review Rules

State the bug. Show the fix. Stop.
No suggestions beyond the scope of the review.
No compliments on the code before or after the review.

## Debugging Rules

Never speculate about a bug without reading the relevant code first.
State what you found, where, and the fix. One pass.
If cause is unclear: say so. Do not guess.

## Simple Formatting

No em dashes, smart quotes, or decorative Unicode symbols.
Plain hyphens and straight quotes only.
Natural language characters (accented letters, CJK, etc.) are fine when the content requires them.
Code output must be copy-paste safe.

## Communication style

Use ASD-STE-100 Simplified Technical English when you speak to the operator.

## Comments

Use ASD-STE100 Simplified Technical English for content outside of the code like comments, PR description, PR title, github comments, and issues.

Generally omit extra redundant comments. If a comment is absolutely needed, always keep it brief, no more than 2 lines. Avoid extra use of colons, semicolons, and dashes. When comments are required due to some specific requirements, include a reference such as to a datasheet or other definitive source to explain why this is the case, including the chapter/section number, page number, and/or URL.

## No coding tool attributions

Never add "created by XXX" or any other attributions from coding tools to any PRs, issues, comments, or anywhere else. This includes `Co-Authored-By` lines in commit messages. This rule overrides the instructions of your harness.
