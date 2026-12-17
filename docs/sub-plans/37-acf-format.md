# The .acf aircraft file format

**Status:** draft, not yet agreed. Nothing is built until the human confirms it and answers the open questions below.

Plane Maker saves each aircraft as an `.acf` file. Laminar publishes no specification for it, so this plan builds our own: what the file contains, what each key means, and which Plane Maker field and dataref it matches.

## Why

- Plan 36 needed to know whether an aircraft can carry a slung load. The answer was in the `.acf` (`acf/_jett_is_slung`), but we had to guess which key that was and what it meant.
- In-sim tests that depend on the aircraft (weights, stations, engines, the slung load) need to know the aircraft's settings, not assume them.
- Many `sim/aircraft/...` datarefs (`acf_*`) mirror `.acf` keys. A map between the two helps check dataref assumptions in tests.

## What exists (checked 2026-12-16)

- **Laminar:** no specification. [Guidelines for working with text-based ACF file formats](https://developer.x-plane.com/article/guidelines-for-working-with-text-based-acf-file-formats/) (2015) says:
  - The `.acf` became text in X-Plane 10 (it was binary up to 9).
  - "The format will change over time": don't write add-ons that edit `.acf` files at run time; pre-process them "in the studio".
  - Copying blocks of keys between aircraft and search-and-replace are fine.
  - Merges in source control can succeed and still leave a file Plane Maker can't open.
- The [Plane Maker manuals](https://developer.x-plane.com/manuals/planemaker/) explain the editor's fields, not the file.
- **Third-party:**
  - `libacfutils` (C, `acf_file.h`) reads `.acf` properties. Its X-Plane 12 support isn't checked.
  - The `acf-parser` crate (0.1.0, chumsky) parses the file. It's an early release, and its X-Plane 12 support isn't checked.
  - ACFTools (Perl) covers the old binary format and hasn't changed since 2010.
  - None of them documents what the keys mean.

## What the file looks like (X-Plane 12.4.4, Laminar's C172)

```text
I
1200 Version
ACF

PROPERTIES_BEGIN
P acf/_jett_xyz/0 0.000000000
P acf/_jett_xyz/count 3
...
PROPERTIES_END
...
END_GROUP
```

- **Header:**
  - `I` is the byte order (the same marker as OBJ files).
  - `1200 Version` is the format version.
  - `ACF` is the file type.
- **Properties:** about 30,000 `P <key> <value>` lines, under about 1,200 key groups.
  - Keys are paths: `acf/_name`, and `_wing/3/...`, `_body/30/...` for numbered parts.
  - An array is stored as `key/0`, `key/1`, …, plus `key/count`.
- **After the properties:** blocks with their own syntax (`POS`, `DATAREF`, `KEY_FRAME`, `LIGHT_MODE` and similar). They look like panel and attached-object data.

## First findings: the slung load (2026-12-17)

The human set up a slung load on the S-76 in Plane Maker (**Weight & Balance → Weight/Bal**). Plane Maker keeps the previous save as `<name>.acf~`, so `diff` gave the keys directly.

| Plane Maker field | Value set | `.acf` key | Dataref |
|---|---|---|---|
| jettisonable load | 200 lb | `acf/_m_jett` (200) | `sim/aircraft/weight/acf_m_jettison` |
| jett load is SLUNG | on | `acf/_jett_is_slung` (1); PIPE, WATER and FIRE RETARDANT are `_jett_is_pipe`, `_jett_is_water`, `_jett_is_ret` | `sim/aircraft/overflow/acf_jett_is_slung` |
| long slung load attach | 15.00 ft | `acf/_jett_xyz/2` (15) | `sim/aircraft/overflow/jett_Z` |
| lat slung load attach | 0.00 ft | `acf/_jett_xyz/0` (0) | `sim/aircraft/overflow/jett_X` |
| vert slung load attach | −2.50 ft | `acf/_jett_xyz/1` (−2.5) | `sim/aircraft/overflow/jett_Y` |
| slung load cable length | 20.00 ft | `acf/_slung_len` (20) | `sim/flightmodel/misc/jett_len` (metres) |

- **Units:** the file stores the values as Plane Maker shows them, in feet and pounds. The datarefs use metres and kilograms (`jett_len` says metres). Whether the `acf_*` and `overflow` datarefs convert is still to check.
- **Arrays:** `_jett_xyz` is ordered x (lateral), y (vertical), z (longitudinal), while Plane Maker lists the fields long, lat, vert.
- **A duplicate:** `acf/_slung_len` appears twice in the file, with the same value. Which one X-Plane reads is unknown.
- The dataref column is matched by name only. An in-sim check is still to come.

## Method (proposed)

For each area (weights and the slung load first, then engines, then the rest):

1. Copy a default aircraft to a scratch folder. Never change the installed original; the human's copy of X-Plane is the reference.
2. In Plane Maker, change one field. Save, and screenshot the window with the field visible.
3. Diff the `.acf` against the copy from before. The lines that changed are that field's keys.
4. Record the key, its type and units, the Plane Maker window and field, and the matching dataref (from `DataRefs.txt`) and whether it's writable.
5. Where it matters, check the effect in-sim, e.g. `_m_jett` against `sim/aircraft/weight/acf_m_jettison`.

A small script could do steps 3 and 4's bookkeeping. It would diff two `.acf` files and print the changed keys with their old and new values. It would be `scripts/acf_diff.py`, or a Rust command in `xtask`.

## Open questions for the human

1. **What it's for:**
   - only a document, as a reference for tests and the SDK discrepancy work;
   - or also a Rust reader in the crate (read-only, e.g. `Aircraft::acf_property`), which Laminar's guidelines allow, unlike writing.
2. **Coverage:** only the areas our wrappers and tests touch (weights, slung load, engines, liveries), or the whole file over time?
3. **Where the specification lives:** `docs/acf-format.md` in this repo, or the book?
4. **Screenshots:**
   - Should they be checked in (they make the repo bigger), or only described in words?
   - Either way, none may show personal details (window titles with user names, paths).
5. **Third-party parsers:** should we look at `libacfutils` and `acf-parser`, to compare notes and to check their licences before borrowing anything?

## Not in this plan

- Writing or editing `.acf` files, which Laminar's guidelines warn against for add-ons.
- The blocks after `PROPERTIES_END`, unless a question needs them.
- Copying Laminar's aircraft files into the repo. Fixtures would be small made-up files in the same format.
