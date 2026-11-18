# Third-party material

Every piece of third-party data or code embedded in Tethys binaries is listed here with
its source, licence and the sha256 of the exact file it was generated from (D-19). Raw
downloads are never committed; only the generated Rust tables are. Crates pulled in
through Cargo are covered by their own licences and `Cargo.lock`.

Allowed licences: MIT, Apache-2.0, BSD, ISC, Zlib, CC0, 0BSD or public domain.

## viridis colour map

- **Used in:** `tethys-cli/src/render/tables.rs` as `VIRIDIS` (256 RGB entries, each
  channel = round-half-up(v x 255) of the source floats).
- **Upstream:** <https://raw.githubusercontent.com/BIDS/colormap/master/option_d.py>
  (`cm_data`, 256 rows). Repository: <https://github.com/BIDS/colormap>.
- **Version seen:** `master`, last commit touching the file `bfd574b3acba`
  (2015-08-11), downloaded 2026-11-18.
- **Licence:** CC0 1.0 Universal (public domain dedication) by Nathaniel J. Smith,
  Stefan van der Walt and Eric Firing.
- **sha256 of downloaded source:**
  `b07e28b8ce320eee6ba859c77db2d4416f1946d65ca796a976de9bcb917ed87b`

## vik colour map (Scientific colour maps)

- **Used in:** `tethys-cli/src/render/tables.rs` as `VIK` (256 RGB entries, each
  channel = round-half-up(v x 255) of the source floats).
- **Upstream:** <https://raw.githubusercontent.com/callumrollo/cmcrameri/master/cmcrameri/cmaps/vik.txt>
  (256 lines of three floats). Repository: <https://github.com/callumrollo/cmcrameri>;
  original maps: Crameri, F. (2018). Scientific colour maps. Zenodo.
  <https://doi.org/10.5281/zenodo.1243862>.
- **Version seen:** `master`, last commit touching the file `b41870a0d249`
  (2020-05-06), downloaded 2026-11-18.
- **Licence:** MIT.
- **sha256 of downloaded source:**
  `60c2abfbffdfd9e7567cfeea1387bfe270eb036efe7262fdd7bf713058bacae2`

Licence notice, verbatim from the upstream `LICENSE` file (only the colour map data,
copyright Fabio Crameri, is embedded; none of the Python scripts are used):

```
MIT License

Colormaps in cmcrameri/cm/cmaps:
Copyright (c) 2020 Fabio Crameri

Python scripts and packaging:
Copyright (c) 2020 Callum Rollo

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## font8x8_basic bitmap font

- **Used in:** `tethys-cli/src/render/tables.rs` as `FONT8X8_BASIC` (128 glyphs for
  U+0000..=U+007F, 8 row bytes each, least significant bit = leftmost pixel). Legend
  text is drawn with it; characters outside ASCII are drawn as `?`.
- **Upstream:** <https://raw.githubusercontent.com/dhepper/font8x8/master/font8x8_basic.h>.
  Repository: <https://github.com/dhepper/font8x8>.
- **Version seen:** `master`, last commit touching the file `4876b7049060`
  (2019-06-11), downloaded 2026-11-18.
- **Licence:** public domain, as stated by the author (Daniel Hepper) in the file
  header. The glyphs derive from Marcel Sondaar's font8x8 and IBM VGA fonts, which the
  header describes as public domain. Research assumption A5 records that this claim is
  taken at face value; if it is ever challenged, replace the table with hand-drawn glyphs.
- **sha256 of downloaded source:**
  `49d8df366296b203ca3211bc0672cf2a762135bf12710735b6292756b19dffd5`

## Front-end assets

Front-end files are committed verbatim under `tethys-cli/assets/` and embedded in the
`tethys` binary with `include_bytes!`; the viewer serves them only from a fixed list of
names.

### Leaflet 1.9.4

- **Used in:** `tethys-cli/assets/leaflet.js` and `tethys-cli/assets/leaflet.css`
  (unmodified UMD build), served at `/assets/leaflet.js` and `/assets/leaflet.css` by
  `tethys serve`.
- **Upstream:** <https://unpkg.com/leaflet@1.9.4/dist/leaflet.js>,
  <https://unpkg.com/leaflet@1.9.4/dist/leaflet.css> and the licence from
  <https://unpkg.com/leaflet@1.9.4/LICENSE>. Repository: <https://github.com/Leaflet/Leaflet>.
- **Version seen:** npm `leaflet@1.9.4` (released 2023-05-18), downloaded 2026-11-18.
  The leaflet.js banner reads "Leaflet 1.9.4"; both files match the sha256 integrity
  values unpkg publishes for the package (`?meta`).
- **Licence:** BSD-2-Clause.
- **sha256 of committed files:**
  - `leaflet.js`: `db49d009c841f5ca34a888c96511ae936fd9f5533e90d8b2c4d57596f4e5641a`
  - `leaflet.css`: `a7837102824184820dfa198d1ebcd109ff6d0ff9a2672a074b9a1b4d147d04c6`

Licence notice, verbatim from the upstream `LICENSE` file:

```
BSD 2-Clause License

Copyright (c) 2010-2023, Volodymyr Agafonkin
Copyright (c) 2010-2011, CloudMade
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

### htmx 2.0.11

- **Used in:** `tethys-cli/assets/htmx.min.js` (unmodified minified build), served at
  `/assets/htmx.min.js` by `tethys serve` and configured by the page's `htmx-config`
  meta tag with `allowEval`, `allowScriptTags` and `includeIndicatorStyles` all false.
- **Upstream:** <https://unpkg.com/htmx.org@2.0.11/dist/htmx.min.js> and the licence
  from <https://unpkg.com/htmx.org@2.0.11/LICENSE>. Repository:
  <https://github.com/bigskysoftware/htmx>.
- **Version seen:** npm `htmx.org@2.0.11` (the `latest` 2.x tag), downloaded
  2026-11-18. The file contains `version:"2.0.11"`, is 52,182 bytes, and matches the
  sha256 integrity value unpkg publishes for it (`?meta`).
- **Licence:** 0BSD (Zero-Clause BSD).
- **sha256 of committed file:**
  - `htmx.min.js`: `d6fdc75f204e6bdefa99b69bf1e6d4ac69b8a364f77929f45c13476b4000f717`

Licence notice, verbatim from the upstream `LICENSE` file:

```
Zero-Clause BSD
=============

Permission to use, copy, modify, and/or distribute this software for
any purpose with or without fee is hereby granted.

THE SOFTWARE IS PROVIDED “AS IS” AND THE AUTHOR DISCLAIMS ALL
WARRANTIES WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES
OF MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE
FOR ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY
DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN
AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT
OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.
```
