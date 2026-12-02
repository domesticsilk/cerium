# Bundled anime shaders

These GLSL files come from [Chinna95P/mpv-anime-build](https://github.com/Chinna95P/mpv-anime-build)
at commit `dfaf7df1305ae881232302ac012efb24db0aa324`. Cerium embeds them in the
binary and writes them to its state directory when an anime shader preset is
selected. They are not downloaded at runtime.

| Files | License | Copyright |
|---|---|---|
| `Anime4K_*.glsl`, `Anime4K-Ultra.glsl` | MIT | bloc97; Anime4K-Ultra © 2026 Th-Underscore; FidelityFX FSR © 2021 Advanced Micro Devices, Inc. |
| `Anime4K_AutoDownscalePre_x*.glsl` | Unlicense (public domain) | bloc97 |
| `Anime-Line-Thinner-*.glsl` | MIT | © 2026 Chinna95P |
| `FSRCNNX_*.glsl`, `KrigBilateral.glsl`, `SSimSuperRes.glsl`, `SSimDownscaler.glsl` | LGPL-3.0-or-later | © igv and contributors |
| `adaptive-sharpen-anime-*.glsl` | BSD-3-Clause | © 2015-2021 bacondither |

The MIT, BSD-3-Clause and Unlicense texts are included in the header of each
file. The LGPL-3.0-or-later text is in `LICENSE-LGPL-3.0-or-later.txt`.
