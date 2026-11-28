# MCP server

`repotailor mcp` is a Model Context Protocol server over stdio. It lets an AI tool such as Claude Code, Claude Desktop or Cursor read a repository: status, history, diffs, blame, the conflict forecast and more. **In RepoTailor Free it is read-only**: every tool is marked `readOnlyHint: true`, and the repository's `.git` folder is byte-identical after any call.

```
repotailor mcp /path/to/repository
```

The server sees only the repository you name (and its worktrees). Paths outside are refused. Everything it returns passes through masking: secrets found by the scanner and secrets stored in the keychain become `***`. It makes no network requests.

## Tools

`repo_status`, `log`, `show_commit`, `diff`, `blame`, `branches`, `search_history`, `timeline`, `conflict_forecast`, `explain_command`, `team_rules` and `maintenance_report`. Results come as structured content with the same types as `--json` on the command line.

## Configuration

Claude Desktop (`claude_desktop_config.json`) and other clients that use the `mcpServers` format:

```json
{
  "mcpServers": {
    "repotailor": {
      "command": "repotailor",
      "args": ["mcp", "/Users/you/code/my-repo"]
    }
  }
}
```

On Windows use the path style `C:\\Users\\you\\code\\my-repo`. If `repotailor` is not on your PATH, give the full path to the executable.

Claude Code:

```
claude mcp add repotailor -- repotailor mcp /path/to/repository
```

The protocol versions `2025-06-18`, `2025-03-26` and `2024-11-05` are supported.
