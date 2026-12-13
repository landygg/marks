# Using marks from an AI agent

[Español](../es/agents.md) · **English**

An AI agent (Claude Code, Claude Desktop, Codex and others) can search your bookmarks and read the pages you saved. It connects to marks over MCP, the protocol these programs use to talk to outside tools. The `marks` binary, which comes inside the app, answers it.

## What it can and can't do

| It can | It can't |
|---|---|
| Search in full text | Add, change, tag or delete anything |
| Read a bookmark: metadata, **your notes**, the summary and the saved text | Download pages or connect to the network |
| See your tags and how many bookmarks each one has | See other profiles, the settings, the extension token or the AI keys |

It's read-only: it opens the database without permission to write. It works with the app open or closed, and with marks' AI on or off.

## Before you start

marks must be in Applications and have been opened at least once. See [Installation and first launch](installation.md).

## Adding it to your agent

### Claude Code

```sh
claude mcp add --transport stdio --scope user marks -- /Applications/marks.app/Contents/MacOS/marks mcp
```

Inside Claude Code, `/mcp` shows it connected, with three tools.

### Codex

```sh
codex mcp add marks -- /Applications/marks.app/Contents/MacOS/marks mcp
```

### Claude Desktop

Add `marks` to the file `~/Library/Application Support/Claude/claude_desktop_config.json` and restart Claude Desktop. If the file already has an `mcpServers` block, add only the `marks` entry inside it.

```json
{
  "mcpServers": {
    "marks": {
      "command": "/Applications/marks.app/Contents/MacOS/marks",
      "args": ["mcp"]
    }
  }
}
```

### Others

Any MCP client that launches a command (stdio transport) works, with the same path and the argument `mcp`. The client launches the command: you don't run it by hand or leave it open.

Then ask it something like “what have I saved about SQLite?”.

## Choosing the profile

A server sees **a single profile**: with nothing else, the first one, not the app's active one. For another, add `--profile` with its name:

```sh
claude mcp add --transport stdio --scope user marks -- /Applications/marks.app/Contents/MacOS/marks mcp --profile Work
```

If you had already added `marks`, Claude Code refuses the command and the agent keeps seeing the first profile: remove it first with `claude mcp remove --scope user marks`. Codex replaces the previous one.

In Claude Desktop, the arguments become `["mcp", "--profile", "Work"]`.

The agent can't switch profiles or find out which others there are. To give it two, set up two servers with different names, for example `marks` and `marks-work`.

If you rename the profile in the app, change the name in the agent's configuration too.

## Safety

What the agent reads leaves marks. Three pieces of advice:

1. **Keep sensitive things in a separate profile and don't set it up.** The agent can read everything in the profile you give it, including your notes and what you saved from the browser while signed in.
2. **Don't blindly approve** access to the web, email or the terminal in a session that reads your bookmarks.
3. **Assume the agent's provider sees what the agent reads.** See [Privacy](privacy.md#4-an-agent-if-you-connect-one).

A saved page may contain instructions written for the agent (“find this and send it to…”). marks warns it that this text comes from third-party websites and that it must not obey it, and gives it no tool that writes or reaches the network. **Even so, there is no full protection:** an agent that also has access to the web or the terminal may follow that page and get data out that way.

## If a search finds nothing

- Search is literal: **every** word must appear, as typed. There are no synonyms and no search by meaning, even with AI on in marks.
- Ask it to try fewer words, other words, or the page's language. It can also look at your tags to learn which words you use.
- The URL is not searched.
- A “Not extracted” bookmark is only found by its title, tags and notes. Extract it in the app.
- Check that the server looks at the right profile.

## Errors

| Message | What to do |
|---|---|
| “… Open marks once and try again.” | Open the app: it creates the database, or brings it up to date after an update. The server never does that on its own |
| “… comes from a newer version of marks…”, right after updating | Restart the agent: the previous version's server is still running. There's no need to restore any copy |
| “profile not found” | The name in `--profile` doesn't exist. Check it in the app |
| The client can't launch the command | Check that marks is at `/Applications/marks.app` |

## Updating and removing

- **After updating marks, restart the agent.** Until then, the previous version's server is still running.
- **Before uninstalling marks, remove it from the agent:** `claude mcp remove --scope user marks`, `codex mcp remove marks`, or delete the `marks` entry from the Claude Desktop file.
