# desktop-edits

A very light dock for the top of the Windows screen, with lots of tools. Written in Rust with plain Windows calls: one small program, no installer, no admin rights.

![The dock with the normal look](docs/pictures/normal.webp)

## What is here

| Place | What it holds |
|---|---|
| `source/` | The dock's code. [`source/README.md`](source/README.md) says how it works, what has been checked and what hasn't. |
| `lightdock.exe` | The latest build of that code |
| [`docs/plan.md`](docs/plan.md) | What is being built in version 0.5, and in which order |
| `docs/knowledge-graphs/` | How the parts fit together. Open `index.html` in a browser. There is one graph for the project and one for each program: dock, recorder and camera. |
| `docs/pictures/` | Pictures of the current looks |

## State

Version 0.5 is in progress. Looks (every size, gap and colour can be changed) is built. The ruler changes and the pixel ruler are next, then the recorder.

So far the dock has been tested in the cloud through Wine, not on real Windows. `source/README.md` lists what still needs a real laptop.

## Building

With [Rust](https://rustup.rs) installed:

```
cd source
cargo build --release
```

The builds here are made on Linux with `cargo build --release --target x86_64-pc-windows-gnu`. Building on Windows itself should work the same way but hasn't been tried yet.

Tests run one file at a time, for example `rustc --edition 2021 --test src/looks.rs`, and then start the program it makes. The files with tests are `config`, `store`, `recent`, `measure` and `looks`.

## Working on it

- Work on a branch and open a pull request into `main`.
- Being light comes first. Hidden items aren't read, windows are released when they close, and heavy work runs in a second copy of the program that ends when it is done.
- Sizes and colours come from `source/src/looks.rs`, so use those instead of fixed numbers.
- Names used in the settings and looks files must never change once they have shipped.
- After changing how parts connect, edit `docs/knowledge-graphs/make.py` and run it.
