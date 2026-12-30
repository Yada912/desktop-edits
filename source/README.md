# Light dock, test version 0.5 (steps 1 and 2 of 3: Looks and rulers)

A bar along the top of the screen, in place of the PowerToys dock. Written in Rust.
No installer, no admin rights, and nothing starts with Windows. The internet is used only
by the speed test, only when its button is pressed (Cloudflare, up to about 50 MB).
Settings, the Shelf's list, recent colours and the rulers' choices are small text files in %LOCALAPPDATA%\LightDock.
Grabbed texts are kept in memory only and forgotten when the dock closes.

On the bar: microphone mute, keep awake, text grabber and colour picker with recent picks,
screen ruler, pixel ruler, Shelf, temperatures, CPU, RAM, send, receive, connection speed, graphics, SSD, battery,
charge limit, clock (click copies the time with seconds), settings.
Readings open a page: graph of the last 60 readings, details, temperature.
An item is left off the bar when Windows gives no reading for it.

How it stays small: one timer; hidden items are not read; windows and page data are released
on closing; text reading and the speed test run in a second copy of the program that ends
when they are done.

## Looks
Open it from the bar's right-click menu or from Dock settings. Quick has presets, size, transparency, colours,
font and a floating bar. Everything lists every size, padding, gap, corner and colour, for all windows or for one.
The look is `looks.json` in %LOCALAPPDATA%\LightDock. It is read again within a few seconds of being saved by hand.
Wrong values are skipped and named. A file that can't be read is copied to `looks-not-read.json` and the look stays as it was.
Colours are #RRGGBB or #RRGGBBAA, where AA is how solid the colour is. Ctrl+Alt+Home brings back the normal look.
Frosted glass uses a Windows call that Microsoft doesn't document, so it is off until chosen.

## Screen ruler
A rectangle at real-life size. Drag inside to move it, an edge or corner to resize it; arrow keys
move it by one pixel, and with Shift resize it. Marks sit outside its edges so paper doesn't cover
them. Shows width, length, diagonal and the diagonal's angle from the bottom edge, in mm, cm or in.
Every time it opens it reads the size the maker stored in the screen (EDID, from the registry), or what
Windows reports if there is none. Stored sizes can be wrong, so "Bank card" matches the box to a card
(85.60 x 53.98 mm). That result then wins on that screen, also after a change of resolution or turning the screen,
until "Auto size" is pressed or the screen's shape changes.
Clicking the width, length, diagonal or angle copies it as shown; dragging from a number still moves the ruler.
A finger or pen inside the rectangle is ignored, so paper can be pressed flat; the strip and edges work by touch.

## Pixel ruler
Works on a still picture of all screens. Lines run from the pointer until the colour changes, counted as PowerToys
does: every pixel is compared with the one under the pointer, and red, green and blue may differ by 30 together
(mouse wheel, or - and +: 15 a step). Cross, across, down, or a box to drag; keys 1 to 4.
A click or Enter pins and copies "393 x 240"; clicking one number copies that number; right-click removes a pin,
Backspace the newest, Clear all. Esc or the close button ends it. Millimetres use the screen ruler's scale.
The pointer can't reach the last row of pixels, because Windows would then treat it as a full-screen app.

## Charge limit
The button sends 80 or 100 to ASUS's own driver (device 0x00120057), as G-Helper does.
Nothing is sent until it is first used. After that it is sent again at start and on waking.
MyASUS may keep showing its old setting.

## Checked, through Wine on Linux
Shelf, settings, menus, clipboard, pages, CPU and RAM readings, program lists, colour picker,
box drawing for the text grabber, speed test against a local server with a known speed, the ruler's sizes against known pixels,
the automatic size against a made-up screen, the pixel ruler against boxes of known size in all four modes.
The ruler was checked from card match to final numbers at 100, 125 and 200% display scale.
Looks: presets, sliders, typed values, colour mixing, picking a colour from the screen, one window's own values,
undo, export, import, editing the file by hand, a broken file, Ctrl+Alt+Home.
Idle: about 10 MB and 0.1% of one CPU core (0.4: 7 MB and 0.05%).

## NOT checked: needs real Windows or this laptop
Frosted glass, dropping a look file on the Looks window, the larger touch area, which window lies in front when two overlap,
keyboard focus right after a window opens.
Reading text from a picture, the speed test with Cloudflare, charge limit, fan, microphone,
battery, SSD, graphics and all temperatures, space reserved at the top of the screen, pausing
for full-screen apps and a dark screen, more than one screen, the screen's own stored size, the rulers with real paper and touch, drags
from real apps.

## Known gaps
A picture dragged from a web page arrives as its link, not as a picture.
Each CPU core's own temperature needs a separate sensor service with admin rights. Not built.

## Building
`cargo build --release --target x86_64-pc-windows-gnu`
`--features sample` gives made-up readings and text for looking at the design. Not for real use.
Tests: `rustc --edition 2021 --test src/config.rs`, and the same for `src/store.rs`,
`src/recent.rs`, `src/measure.rs`, `src/edges.rs` and `src/looks.rs`.
`examples/dragpal.rs` is a stand-in program for testing drags.
