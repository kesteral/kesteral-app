# Design

**Reading this as:** a personal research desk app for one owner, in a sharp, dark, precise style taken from the kestrel in the logo.

**Dial:** ENERGY 2 / RHYTHM 2 / MOTION 1

## Direction (the owner's)

Dark by default, with a light theme that works just as well. Near-black surfaces, thin borders, one purple, Inter, boxy corners.
Dense but airy. No badges, no taglines, no helper paragraphs under titles.

## The motif: feathers

Short bars slanted by 18 degrees, after the wing in the logo. They always mean something:

- **How sure:** one, two or three feathers for Not sure, Probably and Sure.
- **How strong:** one to five on a connection.
- **Where you are:** one beside the current page, and a longer one under the open tab.
- **Pick up where you left off:** the large card on the Dashboard is cut by the same slant.

Icons use straight joins and square ends so they belong to the same family.

## Decisions, one line each

| What | Why |
|---|---|
| Purple `#8B5CF6` | The owner's color. It marks what's current, chosen, primary or rated Sure, and nothing else. |
| Red | Only for deleting and for things that went wrong. |
| Dark by default | Long sessions with photos and dense lists; the viewer stays dark in both themes so photos look the same. |
| Inter | The owner's choice. It has clear figures (tabular in numbers) and covers Cyrillic and extended Latin names. |
| 3px corners | Boxy matches the angular logo. Round is kept for photos, search boxes, switches and thin bars. |
| Shadows | Only on things that float: menus, pickers, dialogs, messages. Everything else is separated by a line. |
| One large person on the Dashboard | Going back to who you worked on last is the usual next step, so it's the biggest thing on the page. |
| Numbers in one strip | They're reference, not the point of the page, so they share a panel instead of being four cards. |
| Settings with the title at the left | A page of unrelated groups is found by its headings. |
| Details in four columns | Name, value, rating, actions line up, so a profile can be scanned downward. |
| Motion of 150ms on color and small moves | Feedback only. Nothing loops. A search result flashes once so you can see where you landed. |
| Loading bars after 200ms | Most pages open faster than that, so they never flicker. |

## Rules that tests check

`crates/kesteral-app/src/look.rs` fails the build if:

- text has less than 4.5:1 contrast, or a shape less than 3:1, on any surface it's used on, in either theme;
- a color or corner in `app.css` doesn't come from `tokens.css`, or something new becomes round;
- a class or token is missing or left over;
- a picture has no size or no `alt`;
- an em dash or a word from the "never show" list reaches the screen;
- the window's first color differs from the theme's background.
