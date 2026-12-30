# Light dock, test version 0.4

A bar along the top of the screen, in place of the PowerToys dock. Written in Rust.
No installer, no admin rights, and nothing starts with Windows. The internet is used only
by the speed test, only when its button is pressed (Cloudflare, up to about 50 MB).
Settings, the Shelf's list, recent colours and the ruler's scale are small text files in %LOCALAPPDATA%\LightDock.
Grabbed texts are kept in memory only and forgotten when the dock closes.

On the bar: microphone mute, keep awake, text grabber and colour picker with recent picks,
screen ruler, Shelf, temperatures, CPU, RAM, send, receive, connection speed, graphics, SSD, battery,
charge limit, clock (click copies the time with seconds), settings.
Readings open a page: graph of the last 60 readings, details, temperature.
An item is left off the bar when Windows gives no reading for it.

How it stays small: one timer; hidden items are not read; windows and page data are released
on closing; text reading and the speed test run in a second copy of the program that ends
when they are done.

## Screen ruler
A rectangle at real-life size. Drag inside to move it, an edge or corner to resize it; arrow keys
move it by one pixel, and with Shift resize it. Marks sit outside its edges so paper doesn't cover
them. Shows width, length, diagonal and the diagonal's angle from the bottom edge, in mm, cm or in.
The size a screen reports can be wrong, so the first time it asks for a match with a bank card
(85.60 x 53.98 mm). The result is kept for each screen and follows changes of resolution
and turning the screen on its side. If the screen's shape changes it asks again.
A finger or pen inside the rectangle is ignored, so paper can be pressed flat; the strip and edges work by touch.
Until then it shows "Size not checked" and relies on what Windows reports.

## Charge limit
The button sends 80 or 100 to ASUS's own driver (device 0x00120057), as G-Helper does.
Nothing is sent until it is first used. After that it is sent again at start and on waking.
MyASUS may keep showing its old setting.

## Checked, through Wine on Linux
Shelf, settings, menus, clipboard, pages, CPU and RAM readings, program lists, colour picker,
box drawing for the text grabber, speed test against a local server with a known speed, the ruler's sizes against known pixels.
The ruler was checked from card match to final numbers at 100, 125, 150 and 200% display scale.

## NOT checked: needs real Windows or this laptop
Reading text from a picture, the speed test with Cloudflare, charge limit, fan, microphone,
battery, SSD, graphics and all temperatures, space reserved at the top of the screen, pausing
for full-screen apps and a dark screen, more than one screen, the ruler against real paper and with touch, drags
from real apps.

## Known gaps
A picture dragged from a web page arrives as its link, not as a picture.
Each CPU core's own temperature needs a separate sensor service with admin rights. Not built.

## Building
`cargo build --release --target x86_64-pc-windows-gnu`
`--features sample` gives made-up readings and text for looking at the design. Not for real use.
Tests: `rustc --edition 2021 --test src/config.rs`, and the same for `src/store.rs`,
`src/recent.rs` and `src/measure.rs`.
`examples/dragpal.rs` is a stand-in program for testing drags.
