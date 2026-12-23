# inkling-app

Finds out what is wrong with [inkling](https://github.com/Squidys-Tools/inkling) on your computer, with
your own coding agent. It also works when inkling does not start, or did not install.

```
npx inkling-app@latest triage
```

You need [Node.js](https://nodejs.org) 20 or later (22.13 or later to check the library too), and Claude
Code, Codex or Antigravity. In a Windows PowerShell that refuses to run scripts, write `npx.cmd`.

It writes a folder with a guide, copies of inkling's logs and a check of your library in counts, asks
before it starts your agent, and hands over the terminal. The agent runs on your own account, so what it
reads goes to its provider. It is told never to open your library, and to post nothing until you have
read it and said yes. This package itself sends nothing anywhere.

This is not the inkling app. Get that from [the releases](https://github.com/Squidys-Tools/inkling/releases).
