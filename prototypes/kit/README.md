# strand-kit

The part of a Strand prototype's website that is the same from one prototype
to the next, on vieww's DOM backend (real HTML, drawn by the browser):

- the building blocks screens are made of: `card`, `item`, `pill`, `banner`,
  `btn`, `chip`, `tick`, `toggle`, `bar`, `stat`, `grid`, `wrap`;
- the shell: sign-in screen with a feature slideshow, sidebar on wide
  windows, section strip and swipe between sections on phones;
- `web/site.css`: the font, hover and focus states, and all the motion
  (section slide-in, cards rising one after another, bars growing, switches,
  slideshow progress). Motion is off under "reduce motion";
- `web/fonts/`: Geist, under the Open Font License.

A prototype supplies a `Spec` (its name, colours, sections and a function
from a section to widgets) and calls `strand_kit::start`. `../strandfield` is
the example to copy. `../strandcare` predates the kit: it has its own shell
(it also builds for canvas) and shares only the stylesheet and fonts.

This folder is a library, not a CI project; it is built as part of the
prototypes that use it.
