# Changelog

## 0.5.0

- Make video: writes a page that Help Video Studio films step by step, showing the design being built or taken apart.
- Assistants can use the plugin properly: every command says what it does, and parts can be given by name.
- New read-only command `describe`, which lists the steps, their moves and their text.
- Edit text leaves what you don't change as it was, and can rename groups.
- The guide page offers `window.hvsScene`, so other programs can draw any moment of any step.

## 0.4.0

- Nothing moves until you say so. Before, every part had a planned move from the start.
- Explode: moves the picked parts clear of the rest, or all of them with nothing picked. The direction can be reversed.
- Reset: sends the picked parts home and forgets their moves, or all of them with nothing picked. It replaces Reset all, which laid everything out again.
- The list shows what comes off first at the top, each part's path, and how far the play has got. Before, it was the other way round.
- One list for all tabs, so picked steps stay picked.
- Place by hand is a switch that stays on until you turn it off.
- Play in browser: smooth play with a timeline you can drag. The HTML guide has the timeline too.


## 0.3.0

- Move parts yourself with arrow buttons, in as many directions as you like. Each part keeps its path.
- Place by hand: drag a part with Move/Copy, and the plugin works out the way it went and puts the real part back.
- Keep still, Undo move and Reset all.
- Groups that move as one and have an exploded view of their own.
- Buttons act on the parts you pick in the model. Picking a step lights up its parts.
- A design of loose bodies gets instructions instead of an error.
- The automatic layout finds the way a case opens, and lifts what is inside out after the lid.
- The HTML guide follows the paths and gives each group its own steps.

## 0.2.1

- The Help tab scrolls, in four short sections.
- The panel fits its usual width. Setup and Save have tabs of their own, and the step list shows full part names.
- The step text dialog has a proper title, its fields are in order, and the design stays apart behind it.
- Only Explode Studio has a button in the Plugins group.

## 0.2.0

- Make HTML guide: one interactive web page with the 3D model, every step and a print version.
- Your own heading and instructions for each step.
- A Help tab that explains every button with an example, and hover text on the ribbon button and in the dialogs.
- A new icon. The old one was in a form SolidCraft refuses, so it showed as blank.

## 0.1.0

- Finds the assembly order, takes the design apart, and saves it as an exploded view.
- Earlier, Later, Join and Split to change the order.
