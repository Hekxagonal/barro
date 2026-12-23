# barro-mcp

[Barro](https://github.com/Hekxagonal/barro) is an engine that models organic shapes for 3D printing from named parts joined smoothly. An agent drives it over MCP: it writes a short script, looks at the views, measures the piece and exports the mesh.

This package runs the prebuilt server without installing Rust. The binary for your machine (Windows x64, Linux x64, macOS arm64 or x64) is downloaded from the GitHub release of the same version and checked against the checksum the package carries.

```
claude mcp add barro -- npx -y barro-mcp --viewer
```

Any MCP client that starts a stdio server works the same way: the command is `npx -y barro-mcp`. `--viewer` also opens a live page on `http://localhost:7777`, `--out-dir <DIR>` chooses where exported files go.

The command line comes with it:

```
npx -y -p barro-mcp barro run scene.barro --view out.png
```

`skills/barro/SKILL.md` in this package is the workflow for the agent; for Claude Code, copy the folder to `~/.claude/skills/barro`.

To use binaries you built yourself, set `BARRO_BINARY_DIR` to the folder that holds them.

Documentation, the language and the examples are in the [repository](https://github.com/Hekxagonal/barro). Apache-2.0.
