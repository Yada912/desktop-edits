#!/usr/bin/env python3
"""The knowledge graphs of the dock project. Edit the lists here, then run: python3 make.py
Writes one .json per graph and one page that shows them all."""
import json, pathlib, sys
here = pathlib.Path(__file__).resolve().parent
# state: built, now (being built), planned, later. laptop=True: can only be proven on the laptop.
def graph(name, title, about, columns, links):
    nodes = []
    for column, items in columns:
        for i in items:
            id, label, state, note = i[:4]
            nodes.append(dict(id=id, column=column, name=label, state=state, note=note, **({"laptop": True} if len(i) > 4 else {})))
    ids = {n["id"] for n in nodes}
    assert len(ids) == len(nodes), "a name is used twice"
    edges = []
    for line in links.strip().splitlines():
        a, does, bs = [s.strip() for s in line.split("|")]
        for b in bs.split():
            assert a in ids and b in ids, (name, a, b)
            edges.append({"from": a, "does": does, "to": b})
    lone = ids - {e[k] for e in edges for k in ("from", "to")}
    assert not lone, (name, lone)
    return dict(id=name, title=title, about=about, columns=[c for c, _ in columns], nodes=nodes, links=edges)
L = True
B, N, P, F = "built", "now", "planned", "later"

project = graph("project", "Whole project", "How the separate programs, shared files and rules fit together.", [
 ("What you want", [
  ("goal", "A desktop that looks good and works hard", B, "The reason for the whole project."),
  ("light", "Extremely light", B, "Must not become a bottleneck. Every program is judged by this."),
  ("look", "Everything adjustable", B, "Every size, gap, padding and colour, from very small to big and spacious, with JSON export."),
  ("own", "Own list per program", P, "Photos and recordings never go to the Shelf. Each program keeps its own list."),
 ]),
 ("Programs", [
  ("dock", "Dock", B, "The strip along the top. Version 0.4 is built, and so are Looks and the rulers, the first two steps of 0.5. Has its own graph."),
  ("recorder", "Recorder and transcript", P, "A separate program with its own windows and settings. Has its own graph."),
  ("camera", "Camera", F, "A separate light camera program, after 0.5. Has its own graph."),
 ]),
 ("Build order", [
  ("s1", "Step 1: Looks", B, "Make everything adjustable first, so later windows are built on it."),
  ("s2", "Step 2: Rulers", B, "Automatic size for the screen ruler, click to copy, and the new pixel ruler."),
  ("s3", "Step 3: Recorder", P, "Recording first, then transcript from audio, then live transcript."),
  ("s4", "Later: Camera", F, "Not part of 0.5."),
 ]),
 ("Shared pieces", [
  ("rust", "Rust and plain Windows calls", B, "No big toolkits. Each program is one small file."),
  ("draw", "Drawing code", B, "One small file that draws text, icons, boxes and graphs. Each program can reuse it."),
  ("looks", "Looks file", B, "One readable JSON file of sizes and colours. The recorder can read the same file."),
  ("cloud", "Cloud tests", B, "Everything is tried in the cloud first, with pictures for you to check."),
 ]),
 ("Where it runs", [
  ("laptop", "Your laptop", B, "ASUS Vivobook S 14 Flip. The dock has not run here yet.", L),
  ("clear", "Laptop test", N, "Everything marked with a laptop is tried there before it counts as working.", L),
  ("page", "Picture page", B, "Pictures of the real program, updated after each step."),
  ("plan", "Dock 0.5 plan", B, "The agreed plan with every range and choice."),
 ]),
], """
goal | needs | dock look light
goal | grows with | recorder camera
light | is why we use | rust
light | is why it is separate from the dock | recorder camera
look | is built in | s1
look | is stored in | looks
own | applies to | recorder camera
dock | is changed by | s1 s2
dock | starts and stops | recorder
dock | will open | camera
recorder | is built in | s3
camera | is built in | s4
s1 | comes before | s2
s2 | comes before | s3
s3 | comes before | s4
s1 | makes | looks
dock | is drawn by | draw
recorder | is drawn by | draw
dock | reads | looks
recorder | can read | looks
draw | is written in | rust
cloud | makes pictures for | page
cloud | proves what it can before | laptop
clear | runs on | laptop
plan | sets the order of | s1 s2 s3 s4
""")

dock = graph("dock", "Dock", "What you click, the code behind it, and what that code relies on.", [
 ("On the bar", [
  ("shelf", "Shelf", B, "Keeps files, links and text. Opens out while you drag something over it. Shows the dock's own memory and CPU use.",),
  ("text", "Text grabber", B, "Drag a box over the screen to copy its text. Recent texts sit beside it.", L),
  ("colour", "Colour picker", B, "Magnifier that copies a colour. Right-click a recent one for HEX, RGB, HSL or HSV."),
  ("ruler", "Screen ruler", B, "A real-life size rectangle for measuring paper. Sizes itself, and copies any number you click.", L),
  ("pixel", "Pixel ruler", B, "A cross that runs to the nearest colour edges. Each click pins a measurement until you close it."),
  ("readings", "Readings and pages", B, "CPU, RAM, graphics, SSD, battery, send, receive and temperatures. Clicking one opens a graph page.", L),
  ("speed", "Speed test", B, "Measures download and upload only when you press the button.", L),
  ("charge", "Charge limit", B, "Switches between 80% and 100%.", L),
  ("quick", "Mic, keep awake, clock", B, "Mute the microphone, keep the laptop awake, copy the time with seconds.", L),
  ("rec", "Record button", P, "Starts and stops the separate recorder, with a red dot and the time."),
  ("cam", "Camera button", F, "Comes with the camera program."),
 ]),
 ("Windows it opens", [
  ("settings", "Dock settings", B, "Which items show, where, and how much of each."),
  ("lookswin", "Looks window", B, "Quick has one tiny-to-spacious slider. Everything lists each value."),
  ("popup", "Popups", B, "The Shelf, settings and pages share one window type. It is made on opening and freed on closing."),
  ("menu", "Right-click menus", B, "Our own since 0.5, so Looks can change them."),
  ("over", "Screen overlay", B, "A still picture of the screen used by the text grabber and colour picker."),
 ]),
 ("Code", [
  ("main", "main.rs", B, "The bar itself, its one timer, clicks and messages."),
  ("popuprs", "popup.rs", B, "Draws the Shelf, settings and pages."),
  ("looksrs", "looks.rs", B, "Every size and colour with its limits, presets, and reading and writing JSON."),
  ("editorrs", "editor.rs", B, "The Looks window: sliders, typed values, colour mixing, undo."),
  ("layerrs", "layer.rs, menu.rs", B, "See-through windows, shadows, frosted glass and the right-click menus."),
  ("drawrs", "draw.rs", B, "Text, icons, round boxes and graphs."),
  ("readrs", "read.rs, detail.rs, gpu.rs", B, "Take the readings. Hidden items are not read."),
  ("pixrs", "pixels.rs, edges.rs", B, "The pixel ruler: the still, the pins, and where a colour ends."),
  ("rulerrs", "ruler.rs, measure.rs", B, "The ruler window and its sums."),
  ("pickrs", "pick.rs, recent.rs", B, "The overlay and the lists of recent picks."),
  ("storers", "store.rs, drag.rs", B, "The Shelf's list, dragging and the clipboard."),
  ("config", "config.rs", B, "Which items are on the bar."),
  ("helper", "helper.rs", B, "Runs text reading and the speed test in a short-lived second copy, so their memory is given back."),
  ("mic", "mic.rs", B, "Reads and switches the microphone's mute."),
 ]),
 ("Saved on the laptop", [
  ("f_set", "settings.txt", B, "Items, order, units and the charge limit."),
  ("f_look", "looks.json", B, "Readable and editable by hand. Reloads when saved."),
  ("f_shelf", "shelf.txt", B, "Links to files, and kept text. Removing an item never touches the file."),
  ("f_col", "colours.txt", B, "Recent colours. Recent texts are never saved."),
  ("f_pix", "pixels.txt", B, "The pixel ruler's shape, edge setting and millimetres."),
  ("f_rule", "ruler.txt", B, "Each screen's true scale."),
 ]),
 ("Relies on", [
  ("asus", "ASUS driver", B, "CPU temperature, fan and charge limit, the way G-Helper does it.", L),
  ("win", "Windows counters", B, "CPU, memory, network, disk and battery."),
  ("gfx", "Graphics driver", B, "Graphics use and temperature.", L),
  ("ocr", "Windows text reading", B, "Reads text from a picture on the laptop itself.", L),
  ("cf", "Cloudflare", B, "The only internet use, and only during a speed test.", L),
  ("edid", "Screen's stored size", B, "The physical size the screen reports. Used for automatic ruler size.", L),
  ("recprog", "Recorder program", P, "Separate. The dock only calls it."),
 ]),
], """
shelf | opens in | popup
readings | open a page in | popup
settings | is one of the | popup
lookswin | opens from | settings
text | uses | over
colour | uses | over
pixel | is run by | pixrs
menu | is drawn by | layerrs
popup | is drawn by | popuprs
over | is run by | pickrs
ruler | is run by | rulerrs
readings | come from | readrs
speed | runs in | helper
text | sends its picture to | helper
charge | is sent by | readrs
quick | uses | mic main
shelf | keeps its list with | storers
settings | changes | config
lookswin | changes | looksrs
lookswin | is drawn by | editorrs
popuprs | shows windows through | layerrs
main | gets sizes from | looksrs
popuprs | gets sizes from | looksrs
rulerrs | gets sizes from | looksrs
main | draws with | drawrs
popuprs | draws with | drawrs
rulerrs | draws with | drawrs
config | saves to | f_set
looksrs | saves to | f_look
storers | saves to | f_shelf
pickrs | saves to | f_col
rulerrs | saves to | f_rule
readrs | asks | asus win gfx
helper | asks | ocr cf
rulerrs | asks | edid
pixrs | gets the scale from | rulerrs
pixrs | gets sizes from | looksrs
pixrs | draws with | drawrs
pixrs | saves to | f_pix
rec | starts | recprog
cam | waits for its program, like | rec
""")

recorder = graph("recorder", "Recorder and transcript", "A planned separate program. The dock's button only calls it.", [
 ("You start it from", [
  ("btn", "Dock button", P, "Click starts and stops. Right-click opens live transcript, a file, or the main window."),
  ("app", "Main window", P, "Works without the dock too."),
  ("drop", "Dropped audio or video", P, "Any older recording or separate file."),
 ]),
 ("Sound in", [
  ("micin", "Microphone", P, "Choose which one in its settings.", L),
  ("pcin", "Computer sound", P, "Switch on or off. Lines are then marked You or Computer.", L),
  ("level", "Level meter", P, "Shows that sound is arriving before you rely on it."),
 ]),
 ("What it makes", [
  ("rec", "Recording", P, "Audio saved on the laptop. Can be skipped when you only want text."),
  ("live", "Live transcript", P, "A window you can drag and resize. Each sentence starts a new line, and a long pause starts a paragraph."),
  ("file", "Transcript from audio", P, "From the current recording, an older one or a dropped file, with progress and cancel."),
  ("list", "Its own list", P, "Recordings and transcripts. Never the Shelf."),
  ("save", "Text or subtitles", P, "Copy, search, edit, or save."),
 ]),
 ("Does the work", [
  ("fast", "Live speech model", P, "259 MB download, about 0.5 GB of memory while running. Rough words without punctuation.", L),
  ("good", "Accurate speech model", P, "564 MB download, about 1.9 GB of memory while running. Adds capitals and punctuation.", L),
  ("engine", "sherpa-onnx", P, "Open source speech engine that runs both models on the laptop."),
  ("wasapi", "Windows sound", P, "Records the microphone and what the computer plays.", L),
  ("shared", "Drawing code and Looks", B, "Shared with the dock, so both look alike."),
 ]),
 ("Rules and proof", [
  ("offline", "Stays on the laptop", P, "No sound or text is sent anywhere. Only the models are downloaded once."),
  ("memory", "Memory given back", P, "Models are loaded only while a transcript is being made."),
  ("lang", "Indonesian and English", P, "The language is found automatically."),
  ("tested", "First speech test", B, "Both models got every word right in a clean 13-second Indonesian clip made by a computer voice."),
  ("todo", "Real speech and speed", P, "Noise, mixed languages and the laptop's own speed are not tested yet.", L),
 ]),
], """
btn | starts | rec live
btn | can open | app
app | shows | list level
drop | becomes | file
micin | feeds | rec live level
pcin | feeds | rec live level
wasapi | supplies | micin pcin
rec | goes into | list
rec | can become | file
live | is tidied up into | file
live | uses | fast
file | uses | good
fast | runs in | engine
good | runs in | engine
file | can be saved as | save
live | can be saved as | save
file | goes into | list
app | is drawn with | shared
live | is drawn with | shared
engine | keeps speech private, so it | offline
good | is large, so | memory
fast | understands | lang
good | understands | lang
fast | passed | tested
good | passed | tested
fast | still needs | todo
""")

camera = graph("camera", "Camera", "An idea for later. Only what you have said is decided; the rest is a suggestion.", [
 ("You start it from", [("btn", "Dock button", F, "The dock only opens it."), ("app", "Camera window", F, "A separate, very light program with its own settings.")]),
 ("What it does", [("photo", "Photos", F, "Take a picture with the laptop's camera."), ("video", "Video", F, "My suggestion, not decided."), ("choice", "Camera choice", F, "My suggestion: pick which camera to use.")]),
 ("Where things go", [("list", "Its own list", F, "Decided: photos never go to the Shelf."), ("folder", "A folder you choose", F, "My suggestion, not decided.")]),
 ("Relies on", [("win", "Windows camera", F, "The built-in way to reach the camera.", L), ("shared", "Drawing code and Looks", B, "Shared with the dock."), ("recorder", "Recorder's sound code", P, "Could be reused if video is wanted.")]),
], """
btn | opens | app
app | takes | photo
app | may take | video
app | may offer | choice
photo | goes into | list
video | would go into | list
list | keeps its files in | folder
photo | comes from | win
video | comes from | win
choice | asks | win
app | is drawn with | shared
video | could get sound from | recorder
""")

graphs = [project, dock, recorder, camera]
out = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else here
for g in graphs:
    (out / f"{g['id']}.json").write_text(json.dumps(g, indent=1, ensure_ascii=False) + "\n")
page = (here / "page.html").read_text()
(out / "index.html").write_text(page.replace("/*DATA*/[]", json.dumps(graphs, ensure_ascii=False).replace("<", "\\u003c")))
print({g["id"]: (len(g["nodes"]), len(g["links"])) for g in graphs})
