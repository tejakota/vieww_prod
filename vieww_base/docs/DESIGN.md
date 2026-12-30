# Design decisions

The numbered decisions that comments across the code cite as `docs/DESIGN.md
§N`. The original document was not kept in this repository; this one was put
back together from those comments, so it holds what they rely on and nothing
more. A number missing below is one nothing cites. For how the crates fit
together, read [the architecture pages](architecture/README.md).

Three more retired documents are named in older comments. Read these instead:

| Named | Now |
|---|---|
| `docs/ROADMAP.md`, `docs/PRODUCTION-GAPS.md` | [`PENDING.md`](../PENDING.md) for what is missing, [`TRACKER.md`](../TRACKER.md) for what was done |
| `docs/STABILITY.md` | The version policy in [`RELEASING.md`](release/RELEASING.md) |

## §1 Fine-grained reactivity, and builds without side effects

Reading a signal during a build makes that element depend on it. Writing the
signal marks those elements and no others, so nothing is ever compared to find
out what changed. This only holds if building changes nothing: a build, or a
memo, that writes a signal makes the dependencies unsound. State changes
belong in event handlers and lifecycle hooks.

## §2 Identity is type, key and position

An element is kept across a rebuild when the new widget has the same concrete
type and the same key; without a key, position decides. What may change while a
thing stays itself is state and not identity, which is why one `Flex` covers
both axes.

## §3 The trees live on one thread

Widgets are shared by `Rc`, not `Arc`. Cloning one is a counter going up, which
is what makes describing the whole interface again affordable.

## §4 Geometry is `f32`

It has far more precision than any screen can show. The rule is about pixels:
a latitude, or a time, uses what it needs.

## §6 Builders take `impl Into<WidgetNode>`

Each widget type gets its own `From` implementation. A blanket one for every
`Widget` would collide with the standard library's `From<T> for T`.

## §7 Dependencies point one way

The widget layer describes and never paints, shapes text or holds a
controller. What both sides must name lives below both, in
`vieww-foundation`. Durable state (a scroll position, a text cursor) belongs
to the element layer, so a widget reports the value it would like and never
keeps it.

## §8 Platform differences enter through a platform crate

They live in a `vieww-platform-*` crate, or behind a trait in a core crate once
there are two implementations to design against. Core crates do not test for the
operating system.

## §9 Do not rebuild what an operating system defines

vieww owns its renderer, its layout and its frame loop. Accessibility
protocols, clipboards and trays are different programs on every system, so
those use the crates that exist for them. vieww writes the conversion into them
and no more.

## §11 A feature flag may not change layout

A build with a feature and one without must put every box in the same place.
Text shaping decides sizes, so it is always there. What draws the pixels
decides none, so it may be optional.

## §12 System fonts are loaded on purpose

Scanning them can take seconds, so nothing does it inside a constructor. The
embedded faces are the default, and `App` starts the scan in the background.

## §15 Motion belongs to the framework

Animation is driven by the frame's own clock and never by a widget reading the
time. The easing arithmetic is small and fully specified, and is written here
rather than taken from a crate.

## §16 Editing knows no fonts and no clipboard

Editing a text value is arithmetic on text. What needs the shape of a line, or
the system's clipboard, is refused by name and carried out by whoever has it.

## §17 The platform crate always draws

Core crates build with no renderer. `vieww-platform-winit` exists to put a frame
on a screen, so there the renderer is not optional.
