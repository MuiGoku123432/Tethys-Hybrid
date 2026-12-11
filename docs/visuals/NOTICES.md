# Field guide notices and reproduction

The editable field-guide.src.html includes two first-party images as embedded, resized WebP copies. The archive license credits cfanch06, copyright 2026. The owner requested these images for the Tethys foundation. See the [repository license](../../LICENSE). No image from the exported ChatGPT conversation is included.

Both inputs came from research/phase-0/02-baseline/artifacts/images/fixtures/ at archive commit 743f5d79e04b045161dec9ff359a29a2b99198c8. The fixture index identifies the engine under test as 49c22d4daabb73afeba38cb443e2b8e5088d5f39 in the associated visual assessment. The archive used a 500 × 500 cell window starting at (900,400) in continent (0,0), seed 42. The display derivatives resize each archival image to 448 × 448 pixels using ImageMagick with metadata stripped and WebP quality 82.

| Archive file | Input SHA-256 | Display content |
|---|---|---|
| C02.png | 8f33897aebf60725a3727bff105c33b1116b3c923b0ba0bdfadd6a379efce6d0 | Relief height |
| C03.png | 7b59a3c99082e4e02a52f91ed8b73994aa225306fedcdd4e09d6b7199db85a9a | Diagnostic erosion preview |

The other drawings are original conceptual illustrations. The rendered page embeds HTML, CSS, JavaScript and figure markup from [visual-explainer 0.16.0](https://github.com/nicobailon/visual-explainer). Its license follows. The offline edition uses locally available fonts. No font files are shipped.

To rebuild with that skill installed, run the following from this directory. The small packaging step removes the renderer’s optional Google Fonts links. The source’s content security policy also disables remote resources when the page is viewed.

```sh
node "$VISUAL_EXPLAINER_DIR/kit/render.mjs" field-guide.src.html
python3 -c 'import pathlib,re; p=pathlib.Path("field-guide.html"); p.write_text(re.sub(r"<link\b[^>]*https://fonts\.(?:googleapis|gstatic)\.com[^>]*>", "", p.read_text()))'
```

MIT License

Copyright (c) 2025 Nico Bailon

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
