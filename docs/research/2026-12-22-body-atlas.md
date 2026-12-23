# An atlas of the human body: an idea for after v0.1

Asked by the maintainer on 22 December 2026: a website like Google Earth for the human body, for teaching doctors and nurses, with a JavaScript front end and Cairn behind it. **Saved as a showcase idea. Nothing is built, no repository exists, and it doesn't delay v0.1.**

## The idea

- The whole body from any angle, with skin, bones, nerves, digestion and every other system switched on and off, faded or cut through.
- A zoom from the body to an organ, to a real scan of its tissue, to a blood vessel.
- For each part: its name, function, blood and nerve supply, clinical notes and sources. Guided tours and quizzes.

## What exists

Read about, not tried by hand, except the Human Organ Atlas's own pages.

| | Has | Lacks for this |
|---|---|---|
| [Human Organ Atlas](https://human-organ-atlas.esrf.fr/) | Scans of 103 organs from 67 donors on the day it was read; whole organs at 8 to 20 microns, close-ups at 1; CC BY 4.0; tutorials for the Neuroglancer viewer | Separate organs, not a body; no skeleton, muscles or nerves to switch on |
| Complete Anatomy, BioDigital, Visible Body | Polished, labelled models, sold to schools | Paid, or limited when free; no zoom into real scans was found |
| [human-atlas](https://github.com/ashemag/human-atlas) | React and Three.js under MIT; 15 systems and 2,234 parts from BodyParts3D; search, isolate, pull apart | Male only; nothing microscopic |

No site was found that goes from the whole body to a vessel in one journey. That is a search's result, not proof that none exists.

## How it could be built

- **Front end:** TypeScript, React and Three.js, perhaps starting from human-atlas.
- **Cairn:** search, the details of parts, tours and quizzes, from files until `Std.Db` exists. Models and scans are plain files, where Cairn adds little: this shows Cairn's back end, not its graphics.
- **First version:** one journey, body to kidney to its filtering units and their vessels. More organs only if that one feels right.

## What is hard

1. **Not one person.** The model and the scans come from different people, and the site has to say so.
2. **Not every part.** No open data was found for every small vessel or nerve of a whole body.
3. **Female anatomy.** The open set has a partial skeleton and muscles.
4. **Size.** One scan can pass a terabyte, so only small cut-outs could be hosted. Whether the atlas's servers may be used directly wasn't checked.
5. **Accuracy.** A qualified person has to check every description before doctors or nurses rely on it. A model's draft isn't that.
6. **Licences.** [BodyParts3D](https://dbarchive.biosciencedbc.jp/en/bodyparts3d/lic.html) and the Human Organ Atlas ask for credit. [Z-Anatomy](https://github.com/Z-Anatomy/Models-of-human-anatomy) asks that what is built from it be shared alike, and a few of its parts are non-commercial.

## Before it starts

The maintainer's word, for the project and for its repository; v0.1 released; and somebody qualified who agrees to review the text.
