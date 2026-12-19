# vbie CLI

Build the CLI with `cargo build -p vbie-cli` from `core/`. The binary is `core/target/debug/vbie` relative to the repository root.

## Connect an MCP client

Configure a local stdio server with the absolute path to the `vbie` binary. Start it with these arguments, replacing both example paths with your own:

```sh
vbie mcp --file /path/to/source.vbie.json --save /path/to/draft.vbie
```

The session starts with the input document or an empty artboard if `--file` is omitted. The same 17 Rust tools used by the web editor are available. For example, a client can inspect the document, create a shape, key its position, and view a PNG frame or frame strip. Selection starts empty in this headless host.

`open_document` reloads the file named by `--file` and discards in-memory edits on success. `save_document` writes the session document to the path named by `--save`, replacing that file if it already exists. The output suffix selects binary (`.vbie`) or JSON (`.vbie.json`). File tools are listed only when their paths are supplied, and take no arguments. Ending a session discards changes that were never saved explicitly.

The server uses the [MCP stdio transport](https://modelcontextprotocol.io/specification/2025-03-26/basic/transports). It supports MCP `2024-11-05` and `2025-03-26`. The input line limit is 1 MiB and batches allow up to eight messages. Document files and the sum of string and byte property sizes in a session are each capped at 16 MiB. Each render is capped at 1,048,576 pixels including strip dividers. The server closes the stream after an oversized input line. On Unix, saves are written with owner-only permissions.

`apply_commands` accepts at most one `duplicate` command per tool call, including inside `keyed`. Send separate tool calls to duplicate more than once so each copy is checked against the session budget before the next starts.

## Typed controllers

```sh
vbie codegen-types button.vbie.json --lang ts --out button.ts
vbie codegen-types button.vbie.json --lang dart --out button.g.dart
```

Generated Dart controllers work with `vbie_flutter` through its typed callbacks.
Use the same `VbieController` for the wrapper and `VbieView`:

```dart
final player = VbieController();
final button = ButtonController.fromBindings(player.codegenBindings);
button.setHover(true);
```

The wrapper has no package imports. Its original constructor also supports a
custom implementation of its generated `VbiePlayerTarget` interface.

Run `scripts/check-codegen-types.sh` from the repo to compile generated
TypeScript and Dart and exercise the Flutter controller and ViewModel against
the native runtime.
