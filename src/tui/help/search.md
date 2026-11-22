# The Basics

Start typing in the search bar. Results update automatically.

- `rust serde` finds both words.
- `"vector db"` finds an exact phrase.
- `cont*al` matches continental.

# Search modifiers

| Modifier | Matches |
| --- | --- |
| `wd:` | Working directories containing the text, as in `wd:project`. |
| `user:` | Prompts you wrote. |
| `agent:` | Assistant replies, reasoning, and native summaries. |
| `toolcall:` | Readable tool names and inputs. |
| `toolresult:` | Readable tool output. |
| `dirs:` | Recorded directory paths. |
| `files:` | Recorded file paths. |
| `paths:` | Recorded file and directory paths. |
| `visible:` | Content shown by the Visibility toggles. |
| `hidden:` | Content hidden by the Visibility toggles. |
| `all:` | All indexed text, including session titles. |

# Additional information

## Tips

1. The full session viewer starts with the current query in its Search box.
2. The help filter supports readline-style shortcuts such as `Ctrl+A`, `Ctrl+E`, `Ctrl+W`, `Alt+B`, and `Alt+F`.
3. Searches run after a short pause in typing. An empty query shows recent sessions.

## Query syntax

Use uppercase `AND`, `OR`, and `NOT` to combine terms. Use parentheses to group them, as in `(rust OR go) parser`. Tantivy's lenient parser can search the usable parts of an incomplete query.

In an unquoted word, `*` matches zero or more characters within that word, ignoring case. It also works with fields, as in `user:qui*`.

`wd:` (also `working_dir:`) matches a case-insensitive substring anywhere in the working-directory path. Quote text containing spaces, as in `wd:"Shared Folder"`. The `dirs:`, `files:`, and `paths:` fields match case-insensitive prefixes starting at a path component.

Wrap a whole-term regex in angle brackets, as in `wd:<.*codex/.*8ba3f7e.*>`. Use `.*` for substring matching and `\>` for a literal `>`.

## Filters and visibility

Press `Ctrl+F` to narrow the session list or change which transcript content is searched. By default, bare terms search **Visible** content according to the Visibility toggles. In Filters, `v` selects **Search content**, `Enter` applies changes, `Ctrl+S` applies and saves defaults, and `Ctrl+R` resets to Visible.

Use `visible:`, `hidden:`, or `all:` anywhere in the query to temporarily override **Search content**. Choose one per query. Explicit fields such as `toolcall:` always search their field. Use the Visibility toggles to change what the viewer displays.

**Internal Context** includes Claude continuation summaries, Antigravity polling, restart and hook notices, and trailing memory citations. To show citations, enable **Internal Context** and **Agent Replies**. Claude task notifications and Antigravity task outcomes and errors follow **Tool Results**. Antigravity directory rules follow **AGENTS.md/CLAUDE.md**, and worker messages and checkpoints follow **Agent Replies**.

## Results and highlights

**Time** sorts by last modification. **Relevance** gives extra weight to exact phrases in bare multi-word queries and boosts recent sessions.

Highlights mark matching positive terms and phrases. When a matching fragment is unavailable for a snippet, AICS falls back to conversation text and skips leading setup instructions.
