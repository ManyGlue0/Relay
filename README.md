<p align="center">
  <img src="scripts/icon.svg" width="104" height="104" alt="Relay logo: two overlapping speech bubbles, sky blue in front of lavender">
</p>

<h1 align="center">Relay</h1>

<p align="center">
  <b>A chat client for your models.</b><br>
  Local servers like Ollama and LM Studio, or any OpenAI-compatible API, in one native Windows 11 window that lives in the Holster dock.
</p>

<p align="center">
  <img alt="Windows 11" src="https://img.shields.io/badge/Windows-11-0078D4?style=flat-square">
  <img alt="Built with Tauri 2" src="https://img.shields.io/badge/Tauri-2-24C8D8?style=flat-square">
  <img alt="Rust and React" src="https://img.shields.io/badge/stack-Rust%20%2B%20React-8D79DF?style=flat-square">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-46B086?style=flat-square"></a>
</p>

<p align="center">
  <img src="docs/images/chat-dark.png" width="860" alt="Relay in dark mode: a chat comparing sorting algorithms, with a folded thinking section, a table and highlighted Python code">
</p>

---

## Highlights

- **Agent mode.** Give a model a folder and a task: it reads and edits files, runs commands in PowerShell or Git Bash, keeps a to-do list and asks you when a decision is yours. Every step explains itself in plain words, and every change can be undone. You choose how much it does alone, from asking before each change to Auto, where each command is checked before it runs and risky ones are refused.
- **Any OpenAI-compatible endpoint, and Anthropic's own API.** Ollama, LM Studio, llama.cpp, vLLM, OpenAI, OpenRouter, or your own server. Add it once with its address, test the connection, and its models show up in the picker. A server with more models than you want (LM Studio) can show only the ones you pick. Each provider shows its service's logo, or an icon or image you choose.
- **Claude, natively.** Providers set to *Anthropic* use the Messages API: Claude's thinking shows as a readable summary, signed thinking and web search results carry over between messages, and the conversation stays in Anthropic's prompt cache (5 minutes or an hour, your choice).
- **Web search, for every model.** One switch per chat. Claude on Anthropic's API uses Anthropic's own web search and page reading; every other model gets Relay's (services that copy Anthropic's API too): DuckDuckGo results and pages read as text, no key or account needed.
- **Files, pictures, sound and video.** Add files from the composer's **+** menu, drop files on the chat, or paste a screenshot. Each model gets everything it can take: images as images, audio as audio, video whole to models that watch video (else as stills, plus its sound for models that hear), PDFs as files where the server reads them (else their text; scans without text go as their pages, as images), and Word, PowerPoint, code and text files as text. Click any file to see it in Relay: images and videos big, code and text in a text box, PDFs page by page. Relay knows what each model takes where the server says (LM Studio, Ollama, llama.cpp, OpenRouter) or from its name, warns before you send something it may not take, and lets you correct it per model.
- **Voice messages.** Press the mic, talk, press it again: the recording goes to the model as audio, so a model that hears gets your voice itself, not a transcript.
- **Knows what's online.** The model picker checks your servers each time it opens: models that can't answer right now wait in a folded *Offline* section, and new models on a server appear by themselves.
- **Tools through MCP.** Add MCP servers by command (`npx`, `uvx`, anything) or by address (Streamable HTTP), or import a Claude Desktop config. Relay asks before every tool call (*Allow once*, *Always allow*, *Deny*), and each tool can be set to Ask, Allow or Off.
- **Skills.** Folders of instructions, references and scripts in the Agent Skills format (`SKILL.md`). Models see each skill's name and description and load the rest when a task calls for it; scripts run only after you say yes (or once you trust that skill).
- **Edit, retry, branch.** Edit any of your messages or try a reply again, with the same model or another one. Every version is kept: switch between them with ‹ 1 / 3 ›.
- **Continue.** A reply you stopped, one that broke off with an error, or one cut off at the length limit gets a Continue button: the same model picks up where it stopped, in the same message. llama.cpp, vLLM and Ollama get the reply so far as a half-written answer and go on from mid-sentence; every other server and model (Claude, OpenAI's API, LM Studio, other engines) gets it with a short note asking to go on, since many would quietly start over instead.
- **Thinking effort.** Off, Low, Medium, High, Extra high or Max per chat, next to the model in the composer, sent the ways servers understand it (`reasoning_effort`, chat-template options, Anthropic's `effort`). A server that only knows up to High gets High.
- **It knows you.** Tell Relay your name, what you do and how you like answers in **You**; it's added to every chat, and you can see exactly what models see.
- **Presets.** Saved system prompts with their own temperature, top P, length and effort. Pick one per chat from the **+** menu, or make one the default. (Anthropic's API no longer takes temperature or top P; Claude gets the rest.)
- **Streaming that survives anything.** Replies stream in the background: switch chats, close the window to the tray, or reload, and nothing is lost. `Esc` stops a reply.
- **Reasoning you can fold away.** Thinking models (`reasoning_content`, `reasoning`, or inline `<think>` tags) get a folding "Thought for 12 s" section. Their thinking goes back to the model with earlier replies and tool calls (as `reasoning_content`), so it keeps its train of thought; turn that off in Settings → Models. A server that refuses the field gets the chat without it.
- **Rich answers.** Markdown, tables, syntax-highlighted code with one-click copy, and LaTeX math.
- **Stats.** Speed, tokens and time to first token under every reply; a context meter in the composer; and a Stats page with tokens per day and a table per model.
- **History and search.** Every chat is kept locally and searchable by title and content. Pin the ones you come back to; archive the ones you're done with (they wait in a folded *Archived* group, still searchable, and come back when you write in them). New chats get a short title from the chat's model or one you choose (a small, fast one is plenty).
- **Kind to your server's cache.** Nothing in a request changes from one message to the next except the new part: the system prompt stays put, each message carries its own time, and a title made on the same server comes before the reply. Local servers reuse their prompt cache instead of reading the whole chat again.
- **Holster-native.** Hover Relay's tile in [Holster](https://github.com/ManyGlue0/Holster) to see your latest chats; click one to jump in. When a reply finishes while Relay is in the background, a notification tells you.

## Screenshots

| Light mode | The model picker |
|---|---|
| <img src="docs/images/chat-light.png" alt="The same chat in light mode"> | <img src="docs/images/picker-dark.png" alt="The model picker: LM Studio and OpenRouter models, with an unreachable Ollama model in the folded Offline section"> |

<p align="center">
  <img src="docs/images/models-dark.png" width="640" alt="Settings, Models: LM Studio, OpenRouter and Ollama, each with its own logo">
</p>

## Install

Download `Relay_<version>_x64-setup.exe` from the [latest release](https://github.com/ManyGlue0/Relay/releases/latest) and run it. It installs for your user only; no admin rights needed.

Relay is **Windows 11 only**: it's drawn with native Windows materials (acrylic, rounded corners).

**Updates:** Settings → About → **Check**. Relay downloads the new version from GitHub, checks its signature, and restarts by itself.

### In the Holster dock

Relay is a [Holster](https://github.com/ManyGlue0/Holster) app. Holster is a dock on the edge of your screen for your own tools. With Holster installed, Relay adds its tile by itself the first time it runs: hover it to see your latest chats, click one to jump in. Relay works fine without Holster too.

## Getting started

1. Open Relay and choose **Add a provider**.
2. Pick a preset (Ollama, LM Studio, llama.cpp, vLLM, OpenAI, Anthropic, SpaceXSI, OpenRouter) or paste the address from the service's docs.
3. Add an API key if the service needs one, then **Test connection**.
4. Start typing. Optionally, tell Relay about yourself in **Settings → You**.

| Server | Default address |
|---|---|
| Ollama | `http://localhost:11434/v1` |
| LM Studio | `http://localhost:1234/v1` |
| llama.cpp (`llama-server`) | `http://localhost:8080/v1` |
| vLLM | `http://localhost:8000/v1` |
| OpenAI | `https://api.openai.com/v1` |
| Anthropic | `https://api.anthropic.com/v1` (the API is set to *Anthropic*) |
| SpaceXSI (Grok) | `https://api.x.ai/v1` |
| OpenRouter | `https://openrouter.ai/api/v1` |

Each provider has an **API**: *OpenAI-compatible* (Chat Completions, what most servers speak) or *Anthropic* (the Messages API, for Anthropic and servers that copy it). The Anthropic preset picks *Anthropic*.

The address can be pasted the way the service's docs give it: the base address (`https://api.z.ai/api/anthropic`), the one ending in `/v1`, or the full endpoint (`…/v1/messages`, `…/v1/chat/completions`). Relay shows under the field exactly where requests will go.

Endpoints that don't list their models can still be used: add model ids by hand in the provider's **Models** list. Relay detects each model's context window where the server says it (llama.cpp, LM Studio, Ollama, vLLM, OpenRouter); you can also set it by hand.

## Agent mode

Switch to **Agent** in the title bar. A session works in one folder: pick it with the folder chip in the composer, or leave it empty and Relay makes a workspace for it. The session reads the folder's `AGENTS.md` (or `CLAUDE.md`) and follows it. The model needs to call tools; models that can't carry a "no tools" badge.

- **What it does.** Reads, writes, edits and deletes files in the folder; searches them; runs commands (PowerShell always, Git Bash when installed, cmd.exe if you turn it on in Settings → Agent), in the background too, like a dev server, with the title bar showing what's running. You see each step as the model writes it, titled with what it does. Finished steps fold into one line; open it for the exact commands and their output, or the changed lines.
- **Modes**, from the chip next to the model (`Shift+Tab` cycles): **Ask every time** (each change waits for your OK, diff in front of you), **Accept edits** (changes in the folder just happen; commands still ask), **Auto** (nothing waits: commands, the scripts they start and the Python they run are checked, and steps that could lose something, like deleting outside the folder or the `.git` folder, rewriting git history, uploads or reading keys, are refused with a reason; "Blocked" in the title bar lists them, each with *Run it now*), and **Bypass** (everything runs, except reading keys and passwords). The shield in Auto's title bar lets a folder allow `git push` or a secret variable.
- **Fewer questions.** Commands that only look at the folder never ask, and *Always allow* on a command (`npm test`) stops the questions for it in that folder (Settings → Agent lists them).
- **Talk to it while it works.** A message you send is read after the step it's on. Sent while a step waits for your OK, it declines the step and says why.
- **Undo anything.** Before every step Relay records the folder's files. Any step's card has *Restore to before this*, the files panel shows what the session created, changed or deleted, each file's versions, and all changes as diffs. Retrying an answer that changed files asks whether to put them back first.
- **It asks, it keeps a list.** When a choice is yours, the model asks up to four questions above the message box, a tab each. For longer work it keeps a to-do list floating over the chat.
- **Long sessions.** Near the end of the model's context, it writes a summary of the work so far and carries on from it; a *Summarized here* divider shows where.

## Tools (MCP)

In **Settings → Tools**, add a server:

- **On this PC**: the command and its arguments, as you'd type them, e.g. `npx -y @modelcontextprotocol/server-filesystem C:\Users\me\Documents`. Environment variables (API keys) are kept in Windows Credential Manager.
- **On a server**: a Streamable HTTP address (usually ending in `/mcp`), with an optional bearer token.
- **Import**: paste the `mcpServers` JSON from Claude Desktop, Cursor or VS Code.

Tool servers start with Relay, run without a console window, and end when Relay quits.

## Skills

A skill teaches models one kind of task. It's a folder with a `SKILL.md` (a `name`, a `description`, then instructions in markdown) and whatever else it needs: references, templates, scripts. In **Settings → Skills** you can write one, or add one from a folder or a `.zip` / `.skill` file (adding a skill with the same name updates it).

- Models get each enabled skill's name and description. When a request fits, they load the skill's instructions, read its files, and run its scripts.
- Scripts (`.py`, `.js`, `.ps1`, `.sh`, `.bat`, `.cmd`, `.exe`) ask before every run, unless you turn on *Run scripts without asking* for that skill (or press *Always allow*). They run in Relay's workspace folder, without a console window, for up to 5 minutes. Python scripts need Python installed, and Node scripts need Node. A `.bat` or `.cmd` script never gets arguments with `& | < > ^ % ! " ( )` in them, so a model can't turn an argument into a second command.
- The composer's **+** menu has a switch for skills and one for MCP tools, per chat.

## Web search

Turn on **Web search** in the composer's **+** menu, per chat (new chats start with the switches you used last).

- Claude on Anthropic's API (api.anthropic.com) searches and reads pages with Anthropic's own tools (billed by Anthropic per search).
- Every other model gets Relay's two tools, including models on other services that speak Anthropic's API: a search of DuckDuckGo (its plain results page, no key or account) and a page reader that returns a page's text, in parts for long ones. They run without asking. Relay doesn't read addresses on your computer or local network (not through a redirect or a name that points there either), and the page reader connects directly, not through a proxy.

## Keyboard

| Keys | Does |
|---|---|
| `Enter` | Send (or `Ctrl+Enter`, if you choose that in Settings) |
| `Shift+Enter` | New line |
| `Esc` | Stop the reply, or close what's open |
| `Ctrl+N` | New chat |
| `Ctrl+K` | Search chats |
| `Ctrl+B` | Show or hide the sidebar |
| `Ctrl+,` | Settings |
| Double-click your message | Edit it |
| `Ctrl+V` in the message box | Paste a copied image or file |

## Privacy

- Everything stays on your computer: chats live in a SQLite database in `%APPDATA%\app.relay.desktop\`, and attached files in its `attachments` folder (removed when their chat is deleted). A deleted chat's text is wiped from the database files, not just hidden.
- The microphone is only on while you record a voice message. Windows' microphone setting decides whether Relay may use it.
- API keys are stored in **Windows Credential Manager** (as `Relay/provider/…`), never in Relay's files, and only go to the server they were saved for (a server that redirects elsewhere gets an error, not your key).
- Relay only talks to the endpoints you add, plus Holster on `127.0.0.1`. With Web search on, models other than Claude search DuckDuckGo and read the pages they choose, through Relay. Remote images in replies are shown as links, not fetched, and links open in your browser.

## Build from source

Requirements: Rust (stable), Node 22+, pnpm, and the [Tauri 2 prerequisites](https://tauri.app/start/prerequisites/) for Windows.

```powershell
git clone https://github.com/ManyGlue0/Relay.git
cd Relay
pnpm install
pnpm dev:app        # run "Relay Dev", which keeps its own data beside an installed Relay
pnpm tauri build    # installer in target\release\bundle\nsis\
cd src-tauri; cargo test
```

A build of your own doesn't update itself; [docs/RELEASING.md](docs/RELEASING.md) covers signed release builds and the updater.

## Credits

- Built with [Tauri](https://tauri.app), [React](https://react.dev), [Framer Motion](https://motion.dev), [Lucide](https://lucide.dev) icons, [KaTeX](https://katex.org), [highlight.js](https://highlightjs.org) (through lowlight), [react-markdown](https://github.com/remarkjs/react-markdown) and [rusqlite](https://github.com/rusqlite/rusqlite).
- Tools speak the [Model Context Protocol](https://modelcontextprotocol.io); skills follow the [Agent Skills](https://agentskills.io) format.
- The frameless acrylic window and the taskbar fix come from [Track](https://github.com/ManyGlue0/Track), and the updater from [Holster](https://github.com/ManyGlue0/Holster), by the same author.
- Agent mode's diffs are made with [similar](https://github.com/mitsuhiko/similar) (Apache-2.0); checkpoints store files by SHA-256 ([RustCrypto](https://github.com/RustCrypto/hashes)).
- PDFs are drawn with [pdf.js](https://github.com/mozilla/pdf.js) (Apache-2.0), including its JBIG2, OpenJPEG and qcms decoders, whose licenses ship with the app; PDF text is read with [pdf-extract](https://github.com/jrmuizel/pdf-extract) (MIT).
- Telling money from math (`$5` vs `$x$`) follows the rule [Pandoc](https://pandoc.org) uses for TeX math.
- Provider logos come from [LobeHub Icons](https://github.com/lobehub/lobe-icons) (MIT), re-framed to sit centered. The logos and names are trademarks of their owners (OpenAI, Anthropic, SpaceX, OpenRouter, Ollama, LM Studio, vLLM); Relay uses them only to show which service a provider is, and isn't affiliated with any of them.

## License

[MIT](LICENSE)
