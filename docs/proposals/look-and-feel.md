# Proposal: The Look and Feel of Tomori's Worlds

Status: **proposal**, December 2026. It builds on `rendering-architecture.md` (approved, #551: the tiers Low, High and Ultra, physically based shading in its stage 8, baked light in its stage 10) and `material-model.md` (approved, #571: unique textures baked per chunk in its stage 4; physically based, then baked light, in its stage 5). Where this proposal touches their stages it says how, rather than repeating them. It was written against `origin/main` at `3b2b40e3` (#595), with the material model's stages 2 and 3 (#594, #596, #597) read as they stand, unmerged and awaiting a headset test.

## The request

The maintainer, reviewing stage 3 of the material model (the farmyard's layered ground, `~/.cache/tomori-material-stage3-sheet.png`), December 2026:

> Directionally good, but I'd like to see us improve the overall look and feel.

Earlier, they asked whether the material work would reach "Unreal level". Materials alone won't. In order, what lifts a world's look most is:

1. **light:** shadows, occlusion and sky light, baked where the light does not move;
2. **image:** a tone curve and grade, fog with depth and colour, clean edges;
3. **materials;**
4. **content.**

The target is **the best-looking stylised world on a Quest**, with Ultra going further on the desktop. The faceted, low-poly style stays.

## Recommendation in brief

- **Light and image first, then materials.** Today's farmyard is lit without a shadow, an occluded corner or a tone curve. Those gaps cost the look more than any texture.
- **Bake what does not move.** The farmyard's moon, lanterns and fire never move. Their shadows, the sky's visibility and contact occlusion can be baked on the server through the material model's stage 4. The headset then pays one texture read for them, or nothing on models, which carry them at their faces' corners.
- **Four small stages, each gated on the Quest 3:**
  1. a tone curve and grade for each environment;
  2. sky light, fog in the sky's colour, and rim light;
  3. baked visibility, alongside the material model's stage 4;
  4. glow, and Ultra's extras.
  Together they are estimated at 0.3 to 0.5 ms of the eyes' GPU time on High. The material model's stage 5 then builds on them rather than replacing them.
- **Mock-ups** (section 4) show each step from the farmyard's viewpoints. They are composites of real renders and ray-traced, bake-like buffers, not shaders.

## 1. Where the look falls short today

From the stage 3 sheet and the baseline renders below, ranked by how much each costs the look:

| # | Shortfall | What causes it |
| --- | --- | --- |
| 1 | **No shadows or occlusion.** Nothing casts a shadow: not the moon, the lanterns or the fire. No corner, contact or canopy is darker than open ground. Objects float. The coop's legs, the fence posts, the stepping stones and the benches do not sit in the ground. A trail under palms is lit as the open meadow is | `model.wgsl` shades `surface × (hemisphere + moon·N·L + lamps)` with no visibility term. Sky alone bakes AO and has a moon shadow map (`environment-sky-client`'s `lightmap`, `shadows`) |
| 2 | **No tone curve or grade: murky, flat values.** Linear light is written straight to an sRGB target and clipped at 1. In the arrival, 90% of the pixels lie between 36 and 85 of 255 (luminance), so the deepest shadow and the lit yard are a few steps apart, and colour is greyed. The fire and the lantern glass clip to flat yellow (1% of the close-up of the fire) | no exposure, curve or grade anywhere (`model.wgsl`, `fern.wgsl`, `water.wgsl`, `sky.wgsl`) |
| 3 | **The ambient light is not the sky's.** The ambient is two constants, sky blue above and earth brown below. They are 2 to 12 times as bright as the sky the eye sees (zenith 0.008 to 0.035, ambient 0.10 to 0.20), and the same on every face whichever way it turns towards the sunset's glow. Facets of one material read alike, and the ground and the sky look composited rather than lit by each other | `props::evening::{SKY, GROUND}` beside `sky.wgsl`'s own colours |
| 4 | **Uniform fog of one colour.** `1 − exp(−0.0008 d²)` is nothing within 10 m and steep beyond 20 m. It is the same in the valley as on the terrace, and one grey-blue whatever lies behind, so the far bush becomes a flat wash rather than a silhouette against the sky | the shared haze (#409) |
| 5 | **The fire's and lanterns' light has no shadows or glow.** The fire's flickering lamp (`fire_lamp`) wraps around the ring's stones and logs and through the benches. Nothing glows in the air about a flame or a lantern | lamps without visibility; no halo |
| 6 | **The night has no mood.** The evening palette is a set of constants per environment. Shadows are not cooler, light pools are not warmer, and there is no separation by value between the moonlit and the shaded | constants spread across `props::evening`, `sky.wgsl` and `scenery::lighting_at` |
| 7 | **Edges between materials and objects.** Stage 3's height blend fixed the ground's own edges. Where the ground meets a post, a stone or a wall there is no darkening, so the edge is only a change of colour | no contact occlusion |
| 8 | **Aliasing** is mostly under control: each eye at twice the recommended size with 2× MSAA on a Quest 3 (#527). The risks to come are shadow edges, which baking avoids by filtering them as textures, and specular shimmer once the material model's stage 5 makes surfaces physically based | |

## 2. Techniques that fit the faceted style and the Quest

The Quest 3's budget is tight. At twice the recommended size with 2× MSAA, the eyes took 10.75 ms mean and 11.45 ms at the 95th percentile of a 13.9 ms refresh at 72 Hz (#527), which leaves about 2.4 ms. The material model's stage 3 is estimated at 0.3 to 0.5 ms of that, and its stage 4 is gated at 0.2 ms. So High takes only what is cheap per pixel, and bakes the rest. The Quest costs below are **estimates** by operations a pixel, on stage 3's basis: about 100 operations and two reads cost an estimated 0.3 to 0.5 ms at high foveation. The headset's `GPU over` line is the gate.

| Technique | What it adds | Low | High (Quest 3) | Ultra (desktop) | Where it slots in |
| --- | --- | --- | --- | --- | --- |
| **Tone curve and grade** | Exposure, then an AgX-like curve with a punchier look, then the environment's grade (cool shadows, warm light, saturation). Highlights roll off instead of clipping; values spread | the same curve, per pixel, about 0.05 ms | inline at the end of every world shader, about 30 operations, ≈ 0.1 ms; no extra pass, which a tiled GPU would pay for in full | a post pass on an HDR target, with bloom (below) | new; `rendering-architecture.md` already plans "tone mapping inline … not a pass" |
| **Sky light** | Ambient from the environment's own sky, as nine spherical harmonics computed from its sky function on the CPU: blue above, earth below, the sunset's warmth from the west. Faces turned differently read differently | per vertex | per pixel, about 15 operations, ≈ 0.05 ms | as High | replaces `sky`/`ground` constants; becomes stage 5's irradiance |
| **Fog by height and distance, in the sky's colour** | Thick in the valley and over the meadow, thinning upwards; its colour the sky's along the ray, with the moon's light scattered towards the eye. The far bush becomes a silhouette | per vertex | one function in the shared haze, about 25 operations, ≈ 0.05 to 0.08 ms | as High, with lamps' in-scatter | revises "one haze for everything" (`design/rendering.md`), still one function |
| **Rim light** | A thin edge of sky light on upright faces seen edge-on, so that trunks, posts and facets stay readable against the night | none | about 10 operations, ≈ 0.03 ms | as High | the stylised shading model |
| **Baked visibility** | For each texel or face corner: sky visibility, contact occlusion within about 0.6 m, the moon's soft shadow, and each lamp layer's shadow. This is the biggest single gain (section 4) | per vertex, and the unique texture's coarse mip | one more read on the ground chunks and ≈ 8 operations, ≈ 0.1 ms. Models carry it at each face's corners, 4 bytes a vertex (about 0.6 MB for the farmyard), with no read | as High, and real-time shadows for what moves | **the material model's stage 4** bakes it into the unique set beside occlusion (section 3) |
| **Shadows of what moves** | Hens, people, the swarm and thrown stones: a soft blob or contact shadow, and darker under trees by sampling the bake's visibility at their position | blob | blob, a few quads, ≈ 0.05 ms | cascaded shadow maps from the moon, a cube from the fire | `rendering-architecture.md`'s "a blob under what moves" |
| **A real-time shadow map from the moon** | Exact shadows for everything, moving or not | no | **not by default**: a 2,048² depth pass of the farmyard's ≈ 50,000 triangles plus filtered reads is estimated at 0.5 to 1 ms, a third of the headroom, for what the bake already gives the static scene. Reconsidered for what moves, once measured | cascades, soft (PCSS) | Ultra, #551's stage 11 |
| **The fire's light, flickering, with shadows** | The fire's light layer is baked with its shadows (stones, logs, benches) and scaled live by its flicker, as #551 plans for lights that switch | baked layer | baked layer, in baked visibility | real-time cube shadow | #551's light layers |
| **Halos** | A soft glow in the air about each flame and lantern | an additive sprite each, ≈ 0.02 ms | as Low | bloom and in-scatter | new, cheap |
| **Bloom** | Light spilling from what is brightest | no | no: a blur chain costs a tiled GPU a full read and write of the eyes several times over | yes, on the HDR target | #551's stage 11 |
| **A palette for each environment** | Exposure, grade, fog and sky light as one data set, the environment's `EnvironmentLight`, so that the look of a place is chosen in one place and every tier reads it | free | free | free | `tomori_world::EnvironmentLight` |

Tomori's own panels, text and swarm stay as they are in every tier, as #551 requires, unless the maintainer decides otherwise (question 3).

## 3. A recommended order

Each stage ships alone and passes its gate before the next. Gates are on the Quest 3 at 72 Hz in High, at its default resolution and samples with foveation high, from the census's viewpoints, by the profiler's `GPU over` line against the same build before the stage, as the material model's are. On the desktop, the render tests are drawn in each tier, and the cross-tier check of mean luminance (#551, section 8) is kept.

| Stage | What | Gate | Size |
| --- | --- | --- | --- |
| **Look 1. A curve and a grade** | `EnvironmentLight` gains exposure and a grade; a shared `graded()` beside `hazed()` in `haze.wgsl`, called last by every environment's shader (models, ferns, water, sky, ranges, fire); the farmyard's and Sky's sky and ambient brought into agreement at their new exposure. Independent of the material stack, so it can start now | the eyes ≤ 0.15 ms over before; Tomori's own surfaces pixel for pixel unchanged; the maintainer's review in the headset of the night's black level, which a display shows differently from a monitor | S: 1 PR |
| **Look 2. Sky light, fog and rim** | spherical-harmonic sky light from each environment's sky; height and distance fog in the sky's colour with the moon's in-scatter, replacing the haze's one colour and keeping one function for everything (the text contrast figures in `design/rendering.md` measured again); rim light in the stylised model | ≤ 0.15 ms over Look 1 | M: 1 to 2 PRs |
| **Look 3. Baked visibility** | **with the material model's stage 4, not after it.** Its server bake gains, for each ground chunk, sky visibility with contact occlusion, the moon's visibility and the lamps' layers, as a third four-channel unique texture at 128² (light is low-frequency; about 10 KB a chunk in ASTC 6×6), taking High's reads from 6 to 7. Models get the same four values at each face's corner, in a vertex stream baked by the same code, and ferns one value each. Blob shadows for what moves | ≤ 0.1 ms over the material model's stage 4; the bake ≤ 2 s more on the server; nothing changes before a bake arrives | M: 2 PRs, inside stage 4's L |
| **Look 4. Glow, and Ultra** | halos on every tier; on Ultra, an HDR target with the curve as a post pass, bloom, cascaded moon shadows and the fire's cube shadow for what moves, in-scatter about lamps | ≤ 0.05 ms on High; Ultra within the window's refresh | M: 2 PRs |

**How it combines with the material model's stage 5.** Stage 5 first makes surfaces physically based. They need Look 1's curve, since physically based light is meaningless without exposure. Their ambient is Look 2's sky light, with a prefiltered environment map added for reflections. Stage 5 then bakes light, which replaces Look 3's *visibility × analytic light* with *baked irradiance*, bounce included, in the same unique coordinates and vertex stream, by the same baker. So Look 3's bake is the baker's first output, and nothing is thrown away. If the maintainer prefers fewer stages, Look 3 can wait for stage 5's baked light. The mock-ups suggest it should not: it is the largest step.

## 4. Mock-ups

`~/.cache/tomori-look-sheet.png` has seven rows: the arrival, the trail, the campsite, the upper terrace, the waterfall rock, a wide view over the meadow and a close-up of the fire. Each row has three columns: **the baseline** | **proposed High, Quest 3** | **proposed Ultra, desktop**. Each picture is also in `~/.cache/tomori-look-<viewpoint>-{baseline,high,ultra}.png`. `~/.cache/tomori-look-steps-arrival.png` and `-steps-campsite.png` add one stage at a time, in this order:

1. baseline;
2. the curve and grade;
3. sky light and occlusion;
4. moon and lamp shadows, and rim light;
5. fog and halos, which together are High;
6. bloom, which is Ultra.

- **The baseline is real.** These are renders of #597's head (`8aac598d`) in High from `material_previews`' viewpoints, on an RTX 4090 with 4× MSAA, as the stage 3 sheet's are.
- **The proposed looks are approximations**, composited offline, not drawn by any shader. They were made from three things.
  - *Real renders* of the same scene split into its light (ambient, moon, lamps, and the emissive surfaces and sky) without haze, from a throwaway branch not for merging. Added up and hazed again, they rebuild the real render to within 0.3 of 255 on average. Fewer than 0.6% of pixels differ by more than 8, all of them on silhouettes.
  - *Ray-traced buffers* standing in for the server's bake: a CPU tracer over the farmyard's own 64,159 triangles, as its common crate builds them, smoothed within each surface as a bake's texels would be. It gave each pixel the moon's soft shadow, the sky's visibility, contact occlusion and the lamps' visibility.
  - *Python* applied the sky light, by relighting each pixel's albedo (its ambient divided by today's hemisphere), then the fog, curve, grade, halos and bloom.
- **What the mock-ups leave out:** bounce light (stage 5's); normal maps' detail under the new sky light, which is folded into the albedo; the hens and anything that moves; and the bake's real resolution (2.7 cm on the ground, at the faces' corners on models), which will be softer than a pixel.
- **What they show, by luminance:** at the campsite the darkest 5% of pixels fall from 29 to 5 of 255 and the brightest 5% rise from 84 to 94. On the trail they go from 31 to 17 and from 71 to 79. The night gets depth and light pools without getting brighter overall. The terrace and the waterfall rock come out darker than the baseline, since their cliffs face away from the sky; their exposure is a per-environment choice.

## Risks

- **The Quest's headroom.** About 2.4 ms remains at the 95th percentile, and the material stages take some of it. Every stage here is gated, the costliest ideas (a real-time shadow map, bloom) are kept off High, and Look 1 and 2 cost operations rather than reads.
- **Blending after the curve.** Inline, each surface is curved before it is blended, so the fire's additive light and translucent surfaces blend in display space. That is acceptable for stylised glows, and exact on Ultra's HDR target.
- **Dark scenes on a headset.** The Quest 3's display shows dark tones differently from a monitor, so each grade is checked in the headset.
- **Bakes and what moves.** A baked shadow does not move with a person standing in it. Blob shadows and sampling the bake's visibility keep what moves grounded, and Ultra adds real-time shadows.

## Open questions for the maintainer

1. **Each environment's mood.** The mock-ups keep the farmyard's moonlit evening: deeper, cooler shadows and warmer pools of light. Is that the farmyard's mood, or should it move earlier, to a dusk with more light in the sky? And what is Sky's?
2. **How stylised the light is.** The mock-ups are physically placed light (long, soft moon shadows, occlusion where it is) with a stylised grade and rim. Should shadows be harder and more graphic, or should light be art-directed beyond the physical: coloured shadows, exaggerated rim?
3. **Tomori's own things.** Should the panels, text and swarm stay exactly as they are, outside the grade, as recommended, or be graded with the world so that they sit in it?
4. **Ultra's divergence.** Ultra's bloom, in-scatter and real-time shadows make the desktop and recordings visibly richer than the headset. Should Ultra diverge that far, or be held to High's look within #551's luminance tolerance?

## Design changes this would make

As each stage is built:

- `rendering.md` gains the grade and the curve and where they apply, the fog replacing "one haze for everything" (still one function), sky light, rim light, halos and baked visibility;
- `environments.md` gains each environment's light as one data set: exposure, grade, fog and sky;
- `farmyard.md` gains its palette, and its bake's visibility channels;
- `docs/proposals/material-model.md` gains, in stage 4, the light texture and the vertex stream.

Until each is built, this document is a proposal, not a requirement.
