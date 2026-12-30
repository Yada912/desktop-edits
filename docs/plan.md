# Dock 0.5 plan

Build order. Pictures are checked after each step.

1. **Looks**: built.
2. **Screen ruler changes and the pixel ruler**: in progress.
3. **The recorder program**: recording, then transcripts from audio, then live transcripts.
4. **The camera program**: later, not part of 0.5.

## Screen ruler

- **Auto size:** the ruler sets its own size each time it opens, from the physical size the maker stored in the screen. The bank card step no longer appears first.
- **Limit:** auto size is only as good as the maker's number. Some external monitors report a wrong one.
- **Bank card check:** stays as an optional button. Its result wins over auto size on that screen, and an "Auto" button goes back.
- **Click to copy:** clicking the width, length, diagonal or angle copies it. Dragging still moves the ruler.

## Pixel ruler

A new button next to the screen ruler. A cross follows the cursor and stretches each way until the colour changes, showing both distances in pixels.

Same as [PowerToys](https://learn.microsoft.com/windows/powertoys/screen-ruler):

- Cross, horizontal only, vertical only, and a box you drag.
- The mouse wheel sets how different a colour must be to count as an edge.
- It measures a still picture of the screen.

Different:

- A click pins the measurement and you carry on.
- Pins stay until Esc or the close button. Right-clicking a pin removes just that one.
- Pinning copies both numbers. Clicking one number on a pin copies only that number.
- Millimetres can show beside the pixels, using the screen ruler's scale.

## Looks

Every size, gap, colour and corner is a setting, for the bar and for every window, from very small and tight to big and spacious. Quick has one slider, colours and presets. Everything lists each value. A look can be exported and imported as JSON.

## Recorder and transcript: a separate program

The dock only has a button that calls it. The program also opens without the dock, and nothing of it runs while it isn't used.

- **Recording:** microphone, computer sound or both, with a choice of devices and a level meter.
- **Its own list:** recordings and transcripts can be played, renamed and deleted there. They never go on the Shelf.
- **Live transcript:** a window you can drag and resize. Each finished sentence starts a new line, and a longer pause starts a new paragraph. Words appear at once in rough form, then a better pass adds capitals and punctuation.
- **Transcript from audio:** from the current recording, one in the list, or any audio or video file.
- **Speakers:** with both sources on, lines are marked "You" or "Computer".
- **Languages:** detected automatically, tested for Indonesian and English.
- **Private:** everything runs on the laptop, through [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx). Its models are downloaded once: a streaming Zipformer (259 MB) for live words, and Whisper large turbo (564 MB) for finished sentences and files. A light mode uses only the first.

## Camera: later

Another very light, separate program that a dock button calls. Photos and videos get their own list in its window.
