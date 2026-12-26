# strand-kit

The design system and shell a Strand prototype's website is built from, on
vieww's DOM backend (real HTML, drawn by the browser).

- `src/lib.rs`: the building blocks (panels, pills, buttons, avatars, icons,
  meters, rings, donuts, column and area charts, tick boxes, switches,
  draggable tickets, drop zones, a slide-to-confirm control) and the shell
  (sign-in screen with a live preview, navigation rail on wide windows,
  section strip on phones, light and dark themes).
- `web/strand.css`: the two themes as CSS variables, the typefaces, every
  component's look, and the motion. Motion is off under "reduce motion".
- `web/strand.js`: pointer gestures the page reports to the application:
  drag and drop, slide to confirm, swipe between sections, numbers that
  count up.
- `web/icons.css`: the icons used, from Lucide (ISC, `icons-LICENSE.txt`).
- `web/fonts/`: Bricolage Grotesque for display and Geist for text, both
  under the Open Font License.

Colours are named in Rust (`INK`, `BRAND`, `C1`...) and written to the page
as CSS variables, so one widget tree serves both themes.

A prototype supplies a `Spec` (its name, sections, sign-in preview and a
function from a section to widgets) and calls `strand_kit::start`.
`../strandfield` is the example to copy.

`web/site.css` is the earlier stylesheet, still used by `../strandcare`,
which has its own shell.

This folder is a library, not a CI project; it is built as part of the
prototypes that use it.
