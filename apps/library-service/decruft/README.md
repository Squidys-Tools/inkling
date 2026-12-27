# decruft

Finds the article in a page and leaves out what is around it. It started as a copy of
[decruft](https://github.com/jamtur01/decruft) 0.2.0 by James Turnbull (MIT, see `LICENSE`), a port
of [defuddle](https://github.com/kepano/defuddle), which the TypeScript service reads pages with.

It is kept here because inkling changes it: finding the article, taking the clutter out and tidying
what is left follow defuddle 0.19.13 step by step, so both services read a page alike. It never
downloads anything, and has no Markdown output and no program of its own.
