# External and Internal Hexagon for SolidCraft

Two commands: **External Hex** creates an external hexagon with a given wrench size (width across flats) and the usual
conical chamfer, **Internal Hex** sinks a hex socket into a face.

## External Hex

![External Hex: dialog and preview](docs/external-hex.png)

| Field | Meaning |
|---|---|
| **Hexagon type** | *Cut from a cylinder*, *Add to a face* or *New body at the origin* |
| **End face** | Cut: the end face of the cylinder, this is the **front**. Add: the face the hexagon stands on, its free end is the front. |
| **Wrench size** | Filled in when you pick the end face of a cylinder: the largest size in whole mm whose hexagon fits into it with its corners (Ø 10: 8, Ø 15: 13, Ø 20: 17), with 0.02 mm of tolerance on the diameter. A size you type stays. |
| **Whole cylinder length** / **Hexagon length** | Length of the hexagon |
| **Edge radius** | Rounds the six long edges between the flats, default 0 (sharp). The suggested wrench size takes it into account. |
| **Chamfered ends** | Front end, Back end, Both ends, No chamfer |
| **Chamfer angle** | Measured from the end face, default 25° |
| **Step inside the flats** | Per side, default 0.2 mm: with wrench size 16 the chamfer meets the end face on Ø 15.6 |
| **Rotation angle** | Turns the hexagon about its axis |

The result is ordinary features: a sketch and an extrude for the hexagon, a sketch and a revolve (cut) for the chamfers.

## Internal Hex

![Internal Hex: dialog and preview](docs/internal-hex.png)

| Field | Meaning |
|---|---|
| **End face** | The face the socket is sunk into, on the axis of its cylinder or else in its middle |
| **Wrench size** | Filled in when you pick the end face of a cylinder: the size of the cap screw (ISO 4762) with this head diameter, or the next smaller one (Ø 13: 6). A size you type stays. |
| **Depth of the socket** | Depth of the hexagon, filled in for the wrench size |
| **Key clearance** | Added to the wrench size, default 0.1 mm |
| **Countersunk mouth** | Cone at the face, with its included angle (default 90°) and how far it reaches outside the corners (default 0.2 mm per side) |
| **Socket bottom** | Flat, or with a 120° drill point below the hexagon |
| **Rotation angle** | Turns the socket about its axis |

The table of cap screws (M1.6 to M48) has not been checked against the current edition of ISO 4762.

## Language

The dialog is in English. SolidCraft (0.78) has no translations for plugins, but it translates any title that is the same as
one of its own texts (*Front* became *Vorne*). The titles are therefore chosen so that they match none of them.

## Limitations

- The dimensions are fixed when the command runs. To change the wrench size, undo or delete the features and run it again.
- Cut the hexagon before chamfering or filleting the cylinder's ends.
- *New body* stands on the XY plane at the origin, its top is the front.

## Installation

Download `external-hex.zip` from **Releases**. In SolidCraft (desktop), choose **Settings > Plugins > Install plugin…** and select the ZIP file. The buttons **External Hex** and **Internal Hex** appear under **Model**.

## Building

`node tests.mjs` writes the test cases, `sh build.sh` builds, tests and packs the ZIP file.

MIT, see [LICENSE](LICENSE).
