# The UX rules

Seven rules every vieww app is held to, what each one means in code, and where
`wright` and `viewwstudio` stand against them. The rules are the product
owner's; the definitions are how a test can tell whether one is kept.

| rule | it means | it is broken when |
|---|---|---|
| **Smooth** | every frame of a change is drawn on time, and no change is one frame long | a pane, sheet or page is there in one frame and gone in the next; a scroll jumps; frames are late |
| **Flowing** | things arrive and leave; nothing is cut in or out | an overlay appears with no entrance, or disappears while it is still being looked at |
| **Sliding** | panes, sheets and pages travel from the edge they belong to | a pane's neighbours snap to fill the space it left |
| **Fluid** | motion follows the hand, keeps its speed when let go, and can be turned round part-way | a drag lags a spring; a release stops dead; a redirect restarts from an end |
| **Gesture** | what can be dragged, swiped, pinched or held can be, with a key or button for the same thing | the only way to do something is a small button |
| **Sensor** | the interface reads what the device says about itself and acts on it | it idles the same glow on a battery at 4% as on the mains |
| **Any device, any graphics** | the same build keeps its pace on a 2017 laptop, a Retina Mac and a software rasterizer, from its smallest window up | effects are chosen by RAM; a layout assumes one window size |

Two things overrule every one of them: a person's **reduce motion** preference,
and a device **measured** dropping frames. Either one and a piece arrives in
place with no journey.

## What the framework gives every app

| piece | where | rule |
|---|---|---|
| `Sprung`, `Press`, `Swipe`, `Pager`, `Enter` | `vieww_ui_kit::flow` (UX-03) | flowing, fluid, gesture |
| `Reveal`, `Sheet`, `Pop`, `travels` | `vieww_ui_kit::layer` (UX-04) | smooth, flowing, sliding |
| haptics, `Tilt`, `ShakeDetector` | `vieww_ui_kit::sense` (UX-03) | sensor, on phones |
| a wheel notch eased over frames; a trackpad scroll that glides on after the lift where the OS sends no momentum | `vieww_platform_winit::wheel` | smooth, fluid |
| the quality governor | `vieww_platform_winit::governor` | any device, any graphics |
| the power source, battery saver | `vieww_platform_winit::power` | sensor |
| `QualityProfile`: blur, shadow, idle-motion and travel gates | `vieww_foundation::quality` | any device, any graphics |
| `Container` draws a hard-edged shadow where blurred ones are off | `vieww_widget` | any device, any graphics |
| `App::min_size` | `vieww_platform_winit` | any device |

### The governor, in one paragraph

A tier is a guess from RAM and cores made before the first frame. The governor
watches the frames an app actually draws (only continuous ones: an animation
or a scroll) half a second at a time. A second of late frames steps down:
first the paid-for effects go (blur, soft shadows, fade layers, idle motion),
then travel (panes and pages arrive in place). Ten frames in a row at more
than two and a half times the budget stop travel at once: no effect given up
would have saved them. Four seconds with half the
budget to spare steps back up, on a quiet frame so nothing flickers
mid-motion; a step up that is undone doubles the wait before the next. On a
battery idle motion stops; while the OS is saving power or running hot the
effects stay off. A person can pin a level, and `VIEWW_QUALITY=full|lean|still`
pins one for a measurement. An app opts in with
`App::govern_quality(&QualityGovernor::new())`; its widgets change nothing.

## Where the two apps stand

`done` was true before this pass, `new` is true as of it, `open` is not yet.

### wright

| rule | state | |
|---|---|---|
| smooth | new | Settings, Help, the crash notice and the toast were one-frame cuts. A wheel notch was a 40-pixel jump. Help overflowed its own card by 280 points. |
| flowing | done / new | Cards, the question deck and replies already arrived on springs. Sheets and notices now have an entrance and an exit. |
| sliding | done / new | Pages slide and the session turns over like a postcard. Settings and Help slide up over a scrim. |
| fluid | done / new | Springs keep their speed. Sheets follow a drag, spring back from a nudge and leave when thrown. |
| gesture | done / new | Swipe pages, pinch for all sessions, hold-and-drag to flip, hold to allow. New: drag a sheet down, or click outside it. |
| sensor | new | Battery pauses idle motion; battery saver and late frames drop effects. Appearance says which and why. |
| any device | new | Every screen and sheet fits from 960x600 up (the window cannot be made smaller) to 1920x1080. Quality follows the frames, with a choice in Appearance. |
| | open | Narrower than 960 needs a wrapping row layout the framework does not have. The GPU rasterizer is not chosen per device (`App::auto_rasterizer`) until it has been measured on real GPUs. Touch-sized targets. |

Tests: `settings_slide_in_and_slide_out`,
`a_sheet_is_thrown_away_by_a_drag_and_closed_by_a_click_outside`,
`where_the_device_may_not_travel_a_sheet_arrives_in_place`,
`everything_fits_from_the_smallest_window_up`,
`the_motion_setting_is_said_in_words_and_remembered` (`app/src/ui/tests.rs`).

### viewwstudio

| rule | state | |
|---|---|---|
| smooth | new | The activity bar, sidebar, right pane and bottom panel appeared and vanished in one frame. |
| flowing | new / open | Tab markers, the segmented thumb and page tracks already eased. The command palette eases in and out now. The dialogs, menus, context menu and tooltips still cut. |
| sliding | new | All four panes slide from their wall and the editor follows them the whole way. |
| fluid | new / open | A pane turned round mid-flight comes back from where it was. Page tracks are still a fixed 420 ms ease, not a spring. |
| gesture | done / open | Dividers drag, the preview pans and zooms. Open: swipe between sidebar views and panel tabs, flick a divider to collapse, pinch to zoom the editor's text. |
| sensor | new | The OS's reduce-motion preference was replaced by `false` in the shell's own accessibility value; it is passed on now. Battery and frame pace reach the chrome through the governor. |
| any device | new / open | The governor is installed and every card's shadow follows it. Open: a stated minimum window size with a fit test, and a setting to pin the level. |

Tests: `tests/pane_motion.rs`.

`Studio::chrome_motion` is off for a shell built headless (a test, a
screenshot, the CLI) and turned on by the window: a picture is of a screen at
rest, and the tests that look at the journey turn it on themselves.

## Checking a new screen against the rules

1. Is anything `if open { widget }`? Use `Reveal`, `Sheet` or `Pop`.
2. Does anything carry a page or pane on a spring of its own? Ask `travels`.
3. Does it draw a shadow or a blur? `Container` and `Glass` already follow the
   profile; a hand-drawn one must read `QualityProfile` itself.
4. Does it fit the app's smallest window? Add it to the app's fit test.
5. Does it have a gesture? Then it has a key or a button too.
