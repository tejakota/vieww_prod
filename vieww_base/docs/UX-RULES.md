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
| `Pop::showing` (keeps its last content while it leaves), `Present` (a scrim that only dims, a card that rises), `Timed` (a value that is a clock's, reduced motion or not) | `vieww_ui_kit::layer`, `flow` | flowing |
| `on_pixel`: a pane in flight sits on whole pixels, so its text is last frame's text somewhere else | `vieww_ui_kit::layer` | smooth, any graphics |
| `Near`, `Spotlight`, over `PointerSense`: a piece that notices the pointer before it arrives | `vieww_ui_kit::near` (UX-05) | sensor |
| a finger beside a small control presses it, over any background; a mouse stays exact | `RenderTree::hit_test_reaching` | gesture, any device |
| `FrameDriver::tap_targets`: every place a tap does something, measured by pressing | `vieww_render` | any device |
| `Wrap`: a row that breaks | `vieww_widget` | any device |
| `App::auto_rasterizer`, the default on phones: CPU or GPU, by measuring | `vieww_platform_winit::rasterizer_choice` | any graphics |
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
mid-motion; a step up that is undone doubles the wait before the next. A low
tier starts without the effects and earns them the same way. On a battery idle motion stops; while the OS is saving power or running hot the
effects stay off. A person can pin a level, and `VIEWW_QUALITY=full|lean|still`
pins one for a measurement. An app opts in with
`App::govern_quality(&QualityGovernor::new())`; its widgets change nothing.

## Where the two apps stand

### wright

| rule | |
|---|---|
| smooth | Settings, Help, the crash notice and the toast arrive and leave; a wheel notch is eased. |
| flowing | Cards, the question deck, replies, sheets and notices all have an entrance and an exit. |
| sliding | Pages slide, the session turns over like a postcard, sheets slide up over a scrim. |
| fluid | Springs keep their speed. Sheets follow a drag, spring back from a nudge and leave when thrown. |
| gesture | Swipe pages, pinch for all sessions, hold and drag to flip, hold to allow (its fill is the hold's own clock, reduced motion or not), drag a sheet down or click outside it. |
| sensor | Cards on Home light as the pointer comes near. Battery pauses idle motion; battery saver and late frames drop effects; Appearance says which and why. |
| any device | Fits from 680x500 up. A finger can press everything. CPU or GPU by measurement. |

Held by `app/src/ui/tests.rs`: `everything_fits_from_the_smallest_window_up`,
`a_finger_can_press_everything`, `a_card_lights_as_the_pointer_comes_near`,
`a_toast_keeps_its_words_while_it_sinks_away`,
`the_allow_fill_follows_the_hold_under_reduced_motion_too`,
`settings_slide_in_and_slide_out`,
`a_sheet_is_thrown_away_by_a_drag_and_closed_by_a_click_outside`.

### viewwstudio

| rule | |
|---|---|
| smooth | No pane, menu, dialog or tooltip is one frame long. |
| flowing | Dialogs, menus, the context menu, the picker, the palette and tooltips ease in and out. |
| sliding | All four panes slide from their wall and the editor follows them the whole way. |
| fluid | Page tracks are springs that keep a finger's speed; a pane turned round in flight comes back from where it was. |
| gesture | Swipe between sidebar views and panel tabs, drag or throw a divider shut, pinch the code's size or the preview's zoom. Each has a key or a button too. |
| sensor | Dividers and the activity bar notice the pointer coming. Battery and frame pace reach the chrome through the governor. |
| any device | Fits from 960x600 up: the panes give way before the editor does (`ui::fit`). A finger can press everything. Settings has Motion and effects. CPU or GPU by measurement. |

Held by `tests/pane_motion.rs` and `tests/fit.rs`.

### What a slide costs to draw

`window_bench` (in both apps' `examples/`) walks the real shell in a real
window on the rasterizer named; `plan_cost` (studio) times the processor's
half of a GPU frame with no GPU. Planning a frame of a studio pane sliding was
330 ms, because every rounded card's clip, border and shadow was a mask the
size of the card and new every frame; the atlas overflowed and the processor
then drew the frame too. They are masks of the edges now, and the planning is
about 2 ms.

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
6. Can a finger press it? Add the screen to the app's `every_screen`, and
   `a_finger_can_press_everything` answers.

## Checking it with real input

`ci/tools/with-headless-gnome.sh COMMAND` runs a command in a private GNOME
session with no screen, on a machine nobody is logged in to;
`ci/tools/mutter-input.py` sends that session's windows real wheel notches,
trackpad swipes and lifts. `VIEWW_REAL_INPUT=mutter` turns on the scenario in
`crates/vieww-platform-winit/tests/wait_loop.rs` that uses both.
