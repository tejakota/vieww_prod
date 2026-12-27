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
- `web/strand.js`: pointer gestures the page reports to the application
  (drag and drop, slide to confirm, swipe between sections) and the motion
  that answers the reader: press ripples, figures that roll to a new value,
  status pills that pop when they change, panels that arrive as they
  scroll into view, a navigation highlight that glides.
- `web/icons.css`: the icons used, from Lucide (ISC, `icons-LICENSE.txt`).
- `web/fonts/`: Geist, under the Open Font License.

Colours are named in Rust (`INK`, `BRAND`, `C1`...) and written to the page
as CSS variables, so one widget tree serves both themes.

A prototype supplies a `Spec` (its name, sections, sign-in preview and a
function from a section to widgets) and calls `strand_kit::start`.
`../strandfield` is the example to copy.

The stylesheet carries a colour scheme per product (`brand-field`,
`brand-care`), named by `Spec::theme`. `../strandfield` and `../strandcare`
are both built this way.

This folder is a library, not a CI project; it is built as part of the
prototypes that use it.
