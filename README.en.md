<div align="center">

# 🧪 K-Lab

**Everything AI on your PC, in one place.**

Install, open, close, update and configure your AI programs, share the GPU between them<br>
and compare new models with the ones you already have.

[Español](README.md) · **English**

</div>

Over time, a PC running local AI fills up with programs: music generators, ComfyUI, LLM servers, voices,
transcription, your own assistants… Each one with its own folder, its own way to start, its version, its
multi-GB models and its web page on a different port. K-Lab brings them together: one sheet per program, one GPU
shared properly and a lab to decide with data which model stays.

## What it does

- **Catalog.** A sheet for each program: version, whether it's running, how much space it takes (models,
  environment, output), which dependencies it uses (Python, torch, CUDA), its logs and its configuration.
- **Open and close.** With each program's own launchers, without touching the program. Its web page opens inside
  the K-Lab window.
- **Update.** Tells you about new versions, how much has to be downloaded, and keeps a copy to roll back.
- **Order.** Each program in its folder by category (audio, image, text, voice…) and every model together and in
  order, without breaking anything that points to them.
- **One door.** Programs ask K-Lab for the LLM and the voice (TTS, STT) through the OpenAI API, and K-Lab picks the
  engine, asks for a GPU turn and loads the model once for everyone.
- **GPU.** VRAM turns between programs, priorities and real per-process measurement. It's
  GPU Swap (the old GPU turn program) built into K-Lab, with the same API.
- **Lab.** The same input to several engines (TTS, music, image, LLM…), results saved with times and VRAM, and
  side-by-side comparison, blind if you want.
- **New models.** Tried in isolation, compared with the installed ones, then adopted or deleted without leftovers.
- **From outside.** The same interface as a web page, on the local network and through KobaNet, also on the phone: in the
  browser or with its [Android app](android/README.md).
- **Looks after itself.** It keeps its own log, backs up its data every day and recovers if a file gets damaged.

## Technology

- **Tauri 2** with the core in **Rust**: a single exe, with a tray icon and start with Windows.
- **React + TypeScript** (Vite) for the interface, the same in the window and on the web.
- **WebView2** to open each program's web page inside K-Lab.

## Status

In daily use, with every phase of the [plan](plan.md) done. How a program is described, in
[docs/manifiestos.md](docs/manifiestos.md); the commands, in [docs/comandos.md](docs/comandos.md); and what K-Lab does about
itself (log, backups, notices and who can get in), in [docs/por-dentro.md](docs/por-dentro.md) (all in Spanish).
