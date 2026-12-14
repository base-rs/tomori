# Proposal: One Model of Geometry and Materials

Status: **approved by the maintainer** (#571), December 2026; first a proposal, November 2026, revised with the maintainer's decisions (section "Decisions"). It refines stages 7, 8 and 10 of `rendering-architecture.md` (approved, #551) and takes precedence over them where they differ. **Stage 1 is built**: the model as data in `tomori-world`, each tier's reduction and budget, the census on CI, and primitives' texture coordinate sets, tangents and layer weights as streams, now in `design/rendering.md` and `design/assets.md`, which take precedence. The material's own layer is `tomori_world::material::Layer`, apart from the render layers' `Layer`; its glow stayed a field of the material, read by `Own` alone, so that the shading model stays a variant's key; and a unique texture says what each of its four-channel textures' channels holds. #568 is renamed `tomori-texture-generator`, its own pull request, its sets' height channel left for stage 3. **Stage 2 has begun**: model drawing moved from `tomori-assets` to `tomori-render` (`tomori_render::models`), with its tests, pixel for pixel, so that `tomori-assets` is free of GPU code and the dependency runs one way; and the fixtures its tests share are `tomori-assets`' `testing` feature. Its material pipeline is built too: variants by features as WGSL overrides, compiled as an environment loads through a pipeline cache kept between sessions, one storage buffer of materials, the environment's textures in two arrays, base colours and normal maps, loaded as they arrive, derivative tangent frames, and `Set(n)`, `TopDown` and `FacePlane` coordinates, each piece varying what is laid on it where its material says; Low, and every tier before textures arrive, draw exactly as before. So are the farmyard's earth, stone and bark on it, generated and served by its server, each by its own coordinates: the ground top-down, 3 m a tile; rocks on each face's plane, 1.5 m, turned and shifted stone by stone, until the generator unwraps them (stage 3); and trunks and branches by coordinates their builders give them, around and up, 1 m (`farmyard.md`). Their gate in the headset is the maintainer's. **Stage 3 is built**: layered surfaces, up to four layers, the most every tier keeps, blended by the mesh's layer weights, Low by each layer's mean at each vertex, High the two strongest at each pixel and Ultra all, meeting by their heights, the base colour's alpha; the server's warning of a material over a tier's budget, by `Environment::with_material`; and the generator's grass, gravel and moss, with every set's height in its base colour's alpha. So are the rock generator's unwrap into texture coordinates, charts unfolded across shared edges, seams on edges, every face at its own size, which the farmyard's river stones, waterfall rock and fire ring are read by; and the farmyard's ground as one layered material, earth, grass, gravel and moss, weighed at each corner by its rules (`farmyard.md`). Its gate in the headset is the maintainer's. The rest is not yet built. It was written against `origin/main` at `b2c841aa` (#566), with step 3's open pull requests #568 to #570 read as they stand.

It builds on the render world and its materials (`tomori-world`, `design/rendering.md`, step 2: #563 to #565), the tiers Low, High and Ultra, the content store by digest (`design/content.md`), and step 3's texture generator, KTX2 in ASTC and BC7, and per-face planar projection (#568 to #570).

## The request

The maintainer, reviewing step 3's first textures (tiling earth, stone and bark laid on the farmyard's faces along the world axis each face's normal is nearest), November 2026:

> We need a more holistic approach… The texture mapping is a bit basic… I think we need to consider how this fits into a proper material system. Even if we implemented megatexture lite, this is something that should be controlled by materials, and the geometry data set should feed into that (e.g. vertex positions, texture coordinates, normals, etc). It feels like we need to come up with a cohesive model first.

Step 3's look showed the limits of one tiling texture a material, projected the same way on everything: the earth repeats as the eye moves over it, with nothing at a larger scale than a tile; the bark's furrows run across the faces of a trunk rather than up it; the stone is stretched where a face leans between two axes. Each is a symptom of the same gap: the material cannot say where its texture coordinates come from, cannot combine more than one surface, and has nothing unique to each place.

## Recommendation in brief

- **Three pieces, each with one job.**
  - **Geometry** says what each vertex carries: positions, normals, texture coordinate sets, colours, layer weights, skinning. Each mesh declares its attributes, and nothing it does not use is stored or fetched.
  - **A material** says how a surface is found from those attributes and from textures. It holds a shading model, a *surface* of a list of *layers*, and *inputs*, each a constant, a texture read by declared *coordinates*, or a procedural function. Whatever its inputs, a material produces the same thing at every pixel: one glTF metallic-roughness surface (base colour, normal, occlusion, roughness, metalness, emission, alpha), which its shading model lights.
  - **The tier** is applied to the material, as data: `Material::features(tier)` reduces what the material declares to what that tier samples and computes. That reduced set of features is the key of a shader variant. Tiers become properties of materials, not code paths of their own.
- **Megatexture lite is one kind of input,** a *unique texture*: a small texture of each chunk (or instance) of its own, baked on the server, holding its macro colour, layer weights, wetness or wear, and occlusion, and later its baked light. It is addressed by a texture coordinate set that chunking generates, and stored as one layer of a texture array, so no page tables, feedback pass or bindless textures are needed. Tiling layers add the fine detail, blended by its weights. At 256² a 7 m chunk (about 2.7 cm a texel) the farmyard's unique textures come to 10 to 15 MB.
- **Coordinates are the material's choice, per input:** a mesh's own sets (authored, or generated by the code that builds the shape where it knows a natural one, such as up a trunk); *top-down* for ground; the plane of *each face*, the fallback for geometry without coordinates; *triplanar*; and *solid*, in world space, for procedural textures (3D textures are a later option on Ultra only). The nearest-axis projection of #569 is not kept as a mode: generated coordinates replace it for rocks, and `TopDown` and `FacePlane` cover the rest.
- **Faceted geometry makes this cheaper, not harder.** Its faces share no vertices, so every attribute can be per face for free. Each face's tangent frame is exact from screen-space derivatives, so no tangents are needed. Its seams fall on edges where the shading already breaks.
- **On wgpu:** one shader source per shading model, composed by features; a pipeline cache keyed by (shading model, vertex streams, features, alpha, sidedness); materials' parameters in one storage buffer; each environment's tiling textures in texture arrays by format and size, and its unique textures in another. These work on the Quest without bindless. Tomori's own swarm, people, panels and text keep their own pipelines, described by the same material data.
- **Migration in five small stages,** each with a gate measured on the Quest 3. The first is the model as data, with no change in the pictures, and #568 landed renamed `tomori-texture-generator`. #569 is redone as the projection modes of a material pipeline. #570 is closed (done: it pointed here), and its textures are redone on that pipeline.

## The model at a glance

```text
 geometry: mesh                        material                                    tier
 ─────────────────────────────         ────────────────────────────────────        ─────────────
 position, normal (per face)           shading model                               Low / High / Ultra
 texture coordinates 0..3       ──┐    surface: layers ← inputs                         │
 colour (each face's variation)   ├──► input = constant × texture(coordinates)          │
 layer weights                    │           | procedural(parameters)                  │
 joints and weights               │    alpha, sides, haze, lamps                        │
 instance: transform, variation,──┘                  │                                  │
   unique texture layer, lights                      ▼                                  ▼
                                       Material::features(tier) ─────────► shader variant key
                                                     │
                                                     ▼
              per pixel: one metallic-roughness surface ──► shading model ──► hazed colour
```

## 1. Geometry

### Attributes

A mesh declares the attributes it carries, by glTF's names where glTF has them. Application-specific ones take glTF's leading underscore, so an authored file can carry them too.

| Attribute | glTF | Type on the GPU | Who uses it |
| --- | --- | --- | --- |
| `Position` | `POSITION` | `f32×3` | everything; required |
| `Normal` | `NORMAL` | `snorm8×4` | lighting; faceted meshes carry each face's own, at each of its corners. Absent, a face's normal comes from screen-space derivatives, as today |
| `Tangent` | `TANGENT` | `snorm8×4`, handedness in `w` | normal maps read by texture coordinates on *smooth* meshes; MikkTSpace at import where a file has none. Faceted meshes need none (below) |
| `TextureCoordinates(0)` | `TEXCOORD_0` | `f32×2`, or `unorm16×2` when quantised | authored mapping; generated where the builder knows one (a trunk's around and along, a plank's grain) |
| `TextureCoordinates(1)` | `TEXCOORD_1` | `unorm16×2` | the *unique* set: a chunk's or an instance's own texture, where baked light also goes, as glTF, Bevy, Godot and Unreal put lightmaps in their second set |
| `TextureCoordinates(2..3)` | `TEXCOORD_2..3` | as set 0 | rare; decals or a second authored mapping |
| `Color` | `COLOR_0` | `unorm8×4`, linear | each face's variation, as `Shapes::polygon` varies it today; multiplies the base colour |
| `LayerWeights(n)` | `_LAYER_WEIGHTS_0..` | `unorm8×4` for each set | how much of each layer, four to a set, at each corner; per face or graded across one. A material with more layers than four reads more sets |
| `Joints`, `Weights` | `JOINTS_0..1`, `WEIGHTS_0..1` | as today | skinning: the hens |
| `Flow`, `Sway` | `_FLOW`, `_SWAY` | `f32×2`, `f32` | a custom shading model's own: the water's flow, the ferns' sway |

- **Streams, not one fat vertex.** Today every model vertex carries all eight of `model.wgsl`'s attributes, joints included. Instead, attributes are stored in up to four vertex buffers: *position*; *shading* (normal, colour); *surface* (texture coordinates, weights, tangents); *skin*. A pipeline binds only the streams its variant reads. Low skips the surface stream, and a later depth-only pass (Ultra's shadow maps) binds the position stream alone.
- **Per instance, not per vertex:** an instance carries its transform, a *variation* seed (as #569's turn and shift for each piece), its *unique texture layer* (which layer of the environment's unique array is its own), and its light list. A chunk is an instance of its own, so its unique layer needs no vertex attribute.
- **Budget:** the farmyard's 47,000 triangles, unshared, are 141,000 vertices. With position (12 bytes), normal (4), colour (4), weights (4) and the unique set (4), that is 28 bytes each, about 4 MB.

### Faceted geometry

The look stays faceted (#551, section 7), and the model keeps it cheap:

- **Each face has its own vertices,** as `Shapes::face` builds them, so normals, colours, weights and coordinates are per face at no extra cost. A hard boundary between two materials, or a seam in a unique texture, can fall on any edge.
- **Tangent frames come from derivatives.** Within a flat face, the screen-space derivatives of position and texture coordinates are constant, so the cotangent frame built from them in the fragment shader is exact. A faceted mesh needs no `Tangent` attribute for normal maps, whatever its coordinates. Smooth authored meshes keep tangents, as glTF expects.
- **Triplanar adds little to a facet.** With one normal over a face, triplanar's three weights are constant across it, so it blends three copies of the texture into a ghosted mix. The face-plane projection is triplanar's limit at infinite sharpness and has no stretch at all. Triplanar stays for smooth meshes and Ultra.

### Unique texture coordinates for chunks

A static mesh that a material gives a unique texture is chunked, as today, at most 7 m across. Each chunk gets `TextureCoordinates(1)` into its own square, with two kinds of chart:

- **The ground chart:** every face of the chunk within about 45° of up, projected top-down onto one chart, so the ground's unique texture is continuous across faces, and across chunks with a texel of border.
- **Face charts:** each steeper face (terrace walls, rocks, cliffs, banks), or each set of coplanar faces, projected onto its own plane and packed beside the ground chart, with a gutter of two texels at the size of the smallest mip sampled. Its edges are the face's edges, where the shading already breaks.

Chunking and its charts move from the client's upload (`Model::chunked`) into `tomori-world`, deterministic and GPU-free, so that the server's baker and every client compute the same chunks and coordinates from the same mesh. The first unique stage can bake the ground chart alone, leaving steep faces without unique data until face charts come (section 6).

### How geometry is produced

| Producer | Attributes it gives | Example |
| --- | --- | --- |
| Environment generators in code (`tomori-environment-*`), on both server and client | position, face normals, colour; layer weights by the generator's own rules (the trail's track is earth, its verges grass); texture coordinates where the shape has a natural mapping; for rocks, an unwrap into proper coordinates (below) | the farmyard's ground, trunks, fence, rocks |
| glTF import (`tomori-assets`) | whatever the file has; flat normals where it has none (as glTF requires); tangents by MikkTSpace where a normal map needs them and the mesh is smooth | the hens, the coop and the workbench when authored |
| Procedural at runtime, by Tomori's own code | position and normal of a unit shape, everything else per instance | the swarm's and people's cubes, diagrams' solids |
| Text and shapes (`tomori-scene`) | position in the panel's plane, colour, glyph atlas coordinates, weight | panels, walls, signs, labels |
| Chunking (`tomori-world`) | the unique set, `TextureCoordinates(1)` | any static mesh with a unique texture |

## 2. Materials

### What a material is

```text
Material
  shading:  Unlit | Own | Stylised | PhysicallyBased | Custom(pipeline)
  surface:  Single(Layer) | Layered { layers: Vec<Layer>, weights: WeightSource, transition: Transition }   -- any length; a tier's budget limits it
  unique:   Option<UniqueTexture>         -- which unique set, and what each channel means
  alpha, sides, hazed, lamps              -- as today
Layer
  base_color, normal, occlusion_roughness_metalness, emissive, height : Input
Input
  Constant(value)
  Texture { texture: TextureReference, coordinates: Coordinates, scale: metres a tile, variation: Variation } × factor
  Procedural { function, parameters }     -- evaluated in the shader
Coordinates
  Set(n, transform)          -- the mesh's own; transform as KHR_texture_transform
  TopDown                    -- world x and z: ground, continuous over faces and chunks
  FacePlane                  -- each face's own plane, upright where it stands: the fallback without coordinates
  Triplanar { sharpness }    -- three reads, for smooth meshes
  Solid                      -- world position in 3D: procedural (a 3D texture is a later Ultra option)
WeightSource
  Vertex | Unique(channels) | Rule(slope, height, …) | a product of these
```

- **The shading model** is the existing `tomori_world::Shading`, with `PhysicallyBased` added, glTF's metallic-roughness on Filament's mobile BRDF as #551's stage 8 describes it. `Stylised` reads the surface's base colour, normal and occlusion and ignores its roughness and metalness. `Unlit` reads base colour and emission. `Own` is Tomori's own light and glow. `Custom` is an environment's pipeline, which may still read the material's inputs through the same bindings (section 4).
- **The surface is glTF's,** so that every glTF material is a `Single` layer read by `Set(n)` coordinates and nothing is lost on import. What glTF lacks, layers beyond one, unique textures, and coordinates other than a mesh's own sets, is Tomori's addition. It always resolves to the same surface glTF defines.
- **Layered surfaces.** A list of layers of any length, ordered from the most prominent to the faintest, weighted by vertex weights, a unique texture's channels, rules (slope from the face's normal, height, distance from water) or their product. The transition is height-aware: each layer's height (the base colour texture's alpha) is added to its weight, and the result is sharpened, `max(h_i + w_i − max_j(h_j + w_j) + depth, 0)`, so that grass gives way to gravel between the stones, not as a cross-fade. A layer's index is a texture array's layer (section 4), so a pixel can choose its own strongest layers without bindless textures. **The limit is a budget each tier declares** (`TierBudget::layers`; the Quest's tiers start at four), not a constant of the model. Weights pack four to an RGBA texture, or four to a vertex weight set, as many as the layers need.
- **Unique textures** carry, by declared channel: macro colour, which multiplies the layers' colour (the variation at 1 to 20 m that tiling cannot give); occlusion; layer weights, four to an RGBA texture; wetness or wear (darker and smoother); and later baked light. A material names a *unique set* (such as the farmyard's ground). The environment maps that set to the digests of its current bake, so a new bake changes bindings, never the material.
- **Variation:** each piece's turn and shift (#569), and, in Ultra, stochastic tiling (three reads blended by a hash of the tile), so that no tile repeats visibly.
- **A texture's mean** is recorded with the texture by whoever makes it: the generator, the importer or the baker. It is a property of the texture, not of the material (`flat_color` in #569). It is what a tier that does not sample the texture uses in its place.

### What each tier does with a material

The reduction is one GPU-free function, `Material::features(tier) -> Features`, tested on CI for every material an environment declares. Its result is both the shader variant's key and the census's count of reads. It keeps the first `TierBudget::layers` of the material's layers and drops the rest, the faintest, on that tier, renormalising the weights; `Features` records how many were dropped. When an environment loads, the server warns for each material over a tier's budget, naming the layers dropped, and the census lists them.

| | **Low** | **High** | **Ultra** |
| --- | --- | --- | --- |
| Shading | `PhysicallyBased` drawn `Stylised`; others as declared | as declared | as declared, with Ultra's light (#551, section 8) |
| Tiling textures | none: each read replaced by its texture's mean | base colour and normal; occlusion, roughness and metalness where the material has a texture for them | all, with stochastic tiling where declared |
| Layers | the tier's budget of them (four to start), weights × each layer's mean, computed per vertex; no reads | the budget's layers (four to start), the two strongest per pixel, height-aware | the budget's layers (at least four), height-aware |
| Unique texture | its macro colour and occlusion, one read at a coarse mip, where the bake has arrived | all its channels, one read for each four-channel texture (two to start) | as High |
| Coordinates | none needed | as declared; `Triplanar` drawn as `FacePlane` | as declared |
| Procedural detail | none | cheap: slope rule, wetness by height, ripples | full: solid noise, parallax where declared |
| Reads a scenery pixel, at most | 1 | 6 | 16 |

So Low draws today's faceted look, enriched by the unique macro colour when a bake exists. A device stepping down a tier changes variants and resident mips, not the scene.

### Grounded in glTF, compared with others

| glTF 2.0 and extensions | In this model |
| --- | --- |
| core metallic-roughness: base colour, metallic-roughness texture, normal (scale), occlusion (strength), emissive, `alphaMode`, `alphaCutoff`, `doubleSided`; each texture's `texCoord` | `Layer`, with `Coordinates::Set(texCoord)`; alpha and sides as today |
| `KHR_texture_transform` | the transform of `Set(n, transform)`, and the scale and variation of the other modes |
| `KHR_materials_unlit` | `Shading::Unlit` |
| `KHR_materials_emissive_strength` | emission above 1, for the fire, lanterns and the swarm's glow, with bloom in Ultra |
| `KHR_texture_basisu` | authored files' textures, transcoded at import, as the controllers' are today. Tomori's own ASTC and BC7 KTX2 files are referenced by digest, outside glTF |
| `KHR_mesh_quantization` | the quantised types above, read from a file as they are |
| `KHR_materials_diffuse_transmission`, `_clearcoat`, `_sheen`, `_transmission` | not now; leaves' light from behind is a `Stylised` term, as #551 plans |
| application attributes with `_` | `_LAYER_WEIGHTS`, `_FLOW`, `_SWAY` |

| Engine | What it does | What Tomori takes |
| --- | --- | --- |
| **Bevy** | `StandardMaterial` mirrors glTF, with `UvChannel` choosing a set for each texture and a `Lightmap` per instance with its `uv_rect` into a shared atlas; `Material::specialize` keys pipelines on the mesh's vertex layout and the material; shader definitions such as `VERTEX_UVS_A` and `VERTEX_TANGENTS`; `ExtendedMaterial` adds inputs and overrides the fragment shader around the PBR functions; bindless materials where supported | the variant key from the mesh's streams and the material's features; per-instance indices into baked data; extending a shading model with inputs rather than writing a pipeline |
| **Godot 4** | `StandardMaterial3D` with triplanar and world triplanar per set, a detail layer blended by a mask, the second set for lightmaps (generated at import); a shader per feature combination, with ubershaders and specialisation constants since 4.4 against compile stutter | per-input coordinates; compiling every variant an environment needs when it loads, not at first draw |
| **Unreal** | material graphs compiled into permutations by static switches and usage; *Quality Switch* and *Feature Level Switch* nodes for mobile; material layers and the landscape's layer blend with height blending; *runtime virtual textures* caching a landscape's layered material into pages that meshes and the landscape sample | tiers as switches inside one material; height-aware layer blending; the idea that a costly layered result is computed once and sampled cheaply, here on the server, per chunk, rather than on the device |
| **id Tech** | MegaTexture in *Enemy Territory: Quake Wars*, then virtual texturing of every surface in *Rage*: a unique texel everywhere, with baked light, streamed in pages by a feedback pass through a page table; costly in storage, with pop-in; later id Tech dropped it | unique data for what tiling cannot give, with baked light in it, but small: low-frequency only, a fixed layer for each chunk instead of pages, fetched whole by digest, with tiling detail on top. No feedback pass, page table or streaming by view |

Ideas only: no dependency is proposed.

## 3. Where inputs come from

| Source | What | Named by | Made |
| --- | --- | --- | --- |
| **Authored assets** | hero objects' textures: the coop, the workbench, the hens, the controllers | the glTF's digest and the image's index in it, or a KTX2 file's digest | offline, with provenance and licence (`assets.md`) |
| **Offline generators** | tiling layers: earth, grass, gravel, moss, stone, bark, wood; normal maps for water | digest; the recipe and seed in the environment's common crate, regenerated and compared in its tests (#570) | by `tomori-texture-generator`; the server generates its environments' sets as its content store reads them (0.66 s for the farmyard's twelve) |
| **Server bakes** | unique textures (macro colour, weights, wetness, wear, occlusion; later baked light); probes | a *unique set*, which the environment maps to the digests of its current bake | by the server's core, from the static scene `tomori-world` describes: deterministic, incremental by chunk (#551, section 6) |
| **On the device** | procedural detail: slope rules, wetness, ripples, flicker, solid noise; the glyph atlas | the function and its parameters in the material | in the shader, at the tier's fidelity |

- **Everything that is bytes goes through the content store by digest,** as `image/ktx2` (#568). A unique set is a KTX2 file for each chunk, 40 to 80 KB, so that an incremental bake refetches only the chunks it changed. Each is uploaded into its layer of the array.
- **A material never names a bake's digest.** Bakes change and materials stay the same: the environment's state names the current digests for each unique set, and the client swaps them in with a fade as they arrive, drawing the tier's fallback until then.
- **Determinism:** the generator's and the baker's outputs are functions of code, seeds and the scene, so that every server makes the same bytes and caches agree.

## 4. Rendering on wgpu

### Variants and pipelines

- **Where it lives.** `tomori-render` owns the material pipeline: the shaders, the variants by feature and tier, the bind groups and the texture arrays. `tomori-world` holds the model as data and no GPU code. `tomori-assets` loads and describes models (glTF import, primitives with their texture coordinate sets, tangents and layer weights) and owns no pipeline. There is **no new crate for the material system**: `tomori-world` is already shared by the server and every client, and `tomori-render` is already where every client's drawing is.
- **Where model drawing is today, and the dependency.** Today `tomori-assets` draws models itself: its `gpu` feature holds `gpu::Renderer`, `GpuModel`, `Batch`, `Lighting` and `model.wgsl`, composed with `haze.wgsl`. `tomori-render` depends on `tomori-assets` with `default-features = false`, and `tomori-assets` depends on `tomori-render` in its tests only (`test-gpu`), which is a cycle only while the drawing and its tests stay in `tomori-assets`. Moving them into `tomori-render` (stage 2) removes the `gpu` feature, `wgpu` and `bytemuck` from `tomori-assets` and its dev-dependency on `tomori-render`, leaving the direction one way: `tomori-render` depends on `tomori-assets` and `tomori-world`, never the reverse. `haze.wgsl` and its `shader` composition stay in `tomori-assets`, which `tomori-render` already uses.
- **One shader source for each shading model,** composed from modules by feature, as Tomori already composes `haze.wgsl` into every shader (`tomori_assets::haze::shader`), now in `tomori-render`: one module for each coordinates mode, layering, the unique texture, each procedural function. Features that change bindings or streams are composed in; numbers are WGSL `override` constants (`PipelineCompilationOptions::constants`) or entries in the material buffer.
- **The pipeline key:** (shading model, vertex streams, `Features`, alpha, sides, pass). An environment's materials have few distinct keys: the farmyard about a dozen in each tier.
- **Compiled when an environment is loaded,** for its tier, never at first draw, with wgpu's pipeline cache on Vulkan kept in the app's cache directory between sessions, so that the Quest compiles each variant once.
- **The shader rule holds:** no uniform struct or array passed by value (`rendering.md`). Materials live in a storage buffer, outside that rule, and are read field by field anyway.

### Bindings and batching

| Bind group | Holds | Changes |
| --- | --- | --- |
| 0, the view | the eye's camera, haze, environment light | once a pass |
| 1, the environment | its materials' storage buffer; its tiling textures in 2D texture arrays, one for each format and size (1,024² ASTC 4×4 sRGB base colours; 1,024² normals; 512² of each); its unique array (256² layers, linear and sRGB); samplers | when the environment, its textures or a bake change |
| 2, a material's own | authored textures of arbitrary size, which fit no array | per authored material only |
| instances | transforms, variation, unique layer, material index, light list range, in one storage buffer with offsets | each frame for what moves |

- **Arrays rather than bindless.** A 2D array's layer is a texture coordinate, so a pixel can pick any layer with no non-uniform descriptor indexing. That works on every adapter Tomori meets, the Quest's included, and lets most of an environment's draws share bind group 1. wgpu's binding arrays (`TEXTURE_BINDING_ARRAY` with non-uniform indexing) are an Ultra optimisation, adopted only if measured to help. The default limit of 256 layers holds the farmyard's 147 chunks and its rocks' unique layers together only if small rocks share one; larger environments use a second array.
- **Batching:** opaque lists sort by pipeline, then by bind group 2 (mostly none), then front to back, as #551 plans. Static chunks of one material merge into one draw where they are adjacent in the index buffer.

### Budgets for each tier

| | Low | High (Quest 3) | Ultra |
| --- | --- | --- | --- |
| Reads a scenery pixel, at most | 1 | 6 | 16 |
| Textures resident, an environment | unique textures' coarse mips only, about 1 MiB | 64 MiB, #551's budget, of which unique textures at most 16 MiB | as High |
| Variants an environment, at most | 16 | 32 | 64 |
| Gate | Low's (#551, section 8) | the eyes at most 11.5 ms at the 95th percentile at 72 Hz, and each stage within its own increase (section 6) | within the window's refresh |

At **256² per 7 m chunk**, about 2.7 cm a texel, two ASTC 6×6 textures with mips come to about 80 KB a chunk, so about 12 MB for the farmyard's 147 chunks (10 to 15 MB with the chunks' differing contents). Each layer weights texture beyond the first adds about 40 KB a chunk.

### Today's pipelines in the model

| Pipeline today | Becomes | Why |
| --- | --- | --- |
| Models (`model.wgsl`, drawn by `tomori-assets`' `gpu` feature today): the farmyard's scenery, the hens | **the material pipeline in `tomori-render`**, drawing moved there from `tomori-assets`, `Stylised` and later `PhysicallyBased`, with variants by feature | it draws most pixels and gains everything here |
| Controllers (`controllers.wgsl`, glTF and KTX2) | the material pipeline, `PhysicallyBased`, `Set(0)` | an authored glTF like any other |
| Sky's platform and shrine (`sky.wgsl`, its build-time lightmap) | the material pipeline, `Stylised`, its lightmap a unique texture on `TextureCoordinates(1)` | its lightmap already is a unique texture |
| The swarm, Tomori's cubes, people, diagrams' solids (`swarm.wgsl`) | **stays its own**, instanced, described by `Own` materials | its contracts (a pixel at least, glow, back faces culled) and its instance layout are its own; it reads no textures |
| Panels, walls, signs, labels, text (`ui_panel.wgsl`, `workspace.wgsl`) | **stays its own**, `Unlit` materials with the glyph atlas | text as glyph meshes, occluders and the order are `rendering.md`'s |
| The sky (`sky.wgsl` of each environment) | **stays its own**, `Custom` in the sky layer; later the source of the environment map | a full-screen pass, no geometry to texture |
| Water (`water.wgsl`) | `Custom` shading, reading standard inputs: a generated normal map by `TopDown`, scrolled by `_FLOW` | its shading is its own; its textures need not be |
| Ferns (`fern.wgsl`) | `Custom` now; later the material pipeline with a sway deformation from `_SWAY` | a deformation is the only thing they need beyond the model pipeline |
| Fire, embers, the marshmallows' trails of light (`fire.wgsl`, `embers.wgsl`) | **stay their own**, additive emission | particles, not surfaces |
| Sky's clouds | **stay their own** | their own passes |

## 5. Worked examples

**The farmyard's ground:** the yard, the trail, the campsite and the upper terrace, chunked.

| | |
| --- | --- |
| Geometry | position; each face's normal; colour (each face's variation, as today); layer weights by the generator's rules, for example earth on the trail's track and the campsite's clearing, grass on the meadow and verges, gravel at the gate and the river's edge, moss on the terrace; the unique set from chunking. Instance: its chunk's unique layer |
| Material | `Stylised`, later `PhysicallyBased`; `Layered` of earth, grass (the ground's texture, not blades), gravel and moss, each a tiling set by `TopDown`, 2 m a tile (four layers, the Quest's budget); steep faces by `FacePlane`; height-aware transitions; weights from the vertex, multiplied by the unique texture's where baked; unique: macro colour and occlusion, weights and wetness |
| Low | each corner's weights × the layers' means × the face's colour, in the vertex shader; the unique macro colour at a coarse mip once baked |
| High | the unique texture (2 reads); the two strongest layers' colour and normal (4 reads), height-blended; a fifth layer, were the generator to add one, dropped here and warned of at load; wetness darkening near the river |
| Ultra | all of its layers within the budget with occlusion, roughness and metalness; stochastic tiling; parallax on gravel if measured worthwhile |

**A rock:** the waterfall rock, the river's stones, the fire ring. Generated texture coordinates are the gold standard; per-face projection is the fallback.

| | |
| --- | --- |
| Geometry | position; each face's normal; colour; **texture coordinates from the generator that makes the rock**, which unwraps it as it builds it: even texel density, seams where facets meet, set 0 in metres for tiling and the same charts packed as `TextureCoordinates(1)` for its unique texture. Instance: variation seed, and its unique layer for a large rock |
| Material | `Single` stone layer by `Set(0)`, 1.5 m a tile, so tiling runs continuously across edges; unique: macro colour (moss, wear) and occlusion baked like a terrain chunk's, through the same path as authored models; wetness by a rule: below the water's level and in the fall's spray, darker and smoother |
| Fallback | until the generator unwraps a rock, and for anything without coordinates: the same layer by `FacePlane`, each face in its own plane, seams at edges, like cut stone; no unique texture |
| Low | the stone's mean × the face's colour; the unique macro colour where baked |
| High | colour and normal (2 reads); the unique texture (1); the wetness rule |
| Ultra | as High, with stochastic tiling. A 3D texture, or a procedural vein field by `Solid`, for cut or broken surfaces is a later option, on Ultra only: it costs memory as a texture, or shader cost as a procedural, which the Quest cannot spare |

**A tree trunk:** the pines', cabbage trees' and podocarps'.

| | |
| --- | --- |
| Geometry | position; each face's normal; colour; `TextureCoordinates(0)` from the builder, around the trunk and up it in metres, so the furrows run up every face. Instance: variation seed |
| Material | `Single` bark layer by `Set(0)`, 1 m a tile; its tangent frame from derivatives; a moss layer by the slope rule on upward and shaded faces in Ultra |
| Low | the bark's mean × colour |
| High | colour and normal (2 reads) |
| Ultra | with the moss layer, height-blended (4 reads) |

**The coop, authored** as a hero object.

| | |
| --- | --- |
| Geometry | from its glTF: position, normals (flat, as the file gives them or glTF's rule makes them), `TEXCOORD_0` painted, `TEXCOORD_1` from the file or generated at import for its unique texture; no tangents needed while it stays faceted |
| Material | `PhysicallyBased` from glTF's core: base colour, metallic-roughness, normal, occlusion; `KHR_texture_transform` where used; unique: occlusion now, baked light later |
| Low | `Stylised`, base colour from its texture's mean; occlusion from the unique texture once baked |
| High | all of its glTF textures (4 reads) and the unique texture (1) |
| Ultra | as High, with Ultra's shadows and reflections |

**The swarm and people:** stylised and emissive.

| | |
| --- | --- |
| Geometry | a unit cube: position and normal per face. Instance: position, scale, colour, glow |
| Material | `Own`, glow by the material and the instance; no textures |
| Every tier | identical, pixel for pixel, as #551 requires of Tomori's own things |

**A panel:** unlit text.

| | |
| --- | --- |
| Geometry | glyph and shape quads in the panel's plane: position, colour, glyph atlas coordinates, weight |
| Material | `Unlit`; its input the glyph atlas, a texture made on the device, by `Set(0)` |
| Every tier | identical |

**Water:** the river, the pool, the waterfall.

| | |
| --- | --- |
| Geometry | position; colour (its depth's tint); `_FLOW` |
| Material | `Custom` water shading; a generated normal map by `TopDown`, two phases scrolled along the flow; later foam from a unique texture where the fall lands |
| Low | today's water, no texture |
| High | two normal reads, Fresnel over the environment map (1 read) |
| Ultra | with planar or ray-traced reflection |

## 6. Migration

### What happens to step 2 and step 3

- **Step 2's `tomori_world::Material`** keeps its shading model, alpha, haze and lamps. Its colour, textures by digest, roughness, metalness and emission move into its one `Layer`, with `Single` as the surface, and its `glow` becomes `Own`'s parameter. `tomori_render::materials` maps it to today's pipelines as now.
- **#568** (the generator, KTX2 in ASTC and BC7, `image/ktx2`, forms by device, the resident loader): **keep**, renamed `tomori-texture-generator`, as crate names take whole words (`design/crates.md`). Its sets gain a height channel in the base colour's alpha, for height-aware blending.
- **#569** (projection per face along the nearest axis): **still to be reworked** as the projection modes of the material pipeline: `TopDown` and `FacePlane` beside `Set(n)`. Nearest-axis projection is not kept as a mode, since rocks get generated coordinates and `FacePlane` is the fallback. Its `Projection` moves from the material onto each texture input, and `flat_color` onto the texture. Rework it in stage 2 rather than merge it as is.
- **#570** (the farmyard's earth, stone and bark): **closed** (done; it pointed at this proposal). Stage 2 redoes it with the right coordinates for each: ground `TopDown`, bark and rocks on their generated coordinates, `FacePlane` for rocks until unwrapped. Its previews, recipes and measurements carry over.

### Stages

Each ships on its own and passes its gate on the Quest 3, at 72 Hz in High at its default resolution and samples with foveation high, from the census's viewpoints, by the profiler's `GPU over` line, against the same build with `-e tomori.tier low`.

| Stage | What | Gate | Size |
| --- | --- | --- | --- |
| **1. The model as data** | `Material` as above in `tomori-world`: `Surface`, `Layer`, `Input`, `Coordinates`, `UniqueTexture`, `Material::features(tier)`. `tomori_assets::Primitive` gains texture coordinate sets, tangents and layer weights, stored as streams. Today's pipelines, still in `tomori-assets` for models, draw it unchanged. #568 lands renamed | render tests pixel for pixel in every tier; the census lists each environment's variants and reads for each tier, within budget, on CI | M: 2 PRs |
| **2. The material pipeline, one layer** | **the model drawing moves from `tomori-assets` to `tomori-render`** (`gpu::Renderer`, `model.wgsl` and their tests; the `gpu` feature and the dev-dependency on `tomori-render` go), and becomes the material pipeline: variants by features, compiled at load, the pipeline cache, the material buffer, environment texture arrays, derivative tangent frames; coordinates `Set(n)`, `TopDown`, `FacePlane`. The farmyard's earth, stone and bark again, each by its own coordinates; trunks given coordinates by their builder; rocks on `FacePlane` until the generator unwraps them (stage 3's work, or sooner) | High's eyes at most 0.3 ms over Low's at each viewpoint; the maintainer's review of previews and in the headset | M to L: 3 PRs |
| **3. Layered ground** | layered surfaces of any length, within each tier's budget, with vertex weights and height-aware blending, and the server's warning for a material over budget; the rock generator's unwrap into texture coordinates; the generator's grass, gravel and moss with heights; the farmyard's ground weighted by its generators' rules | at most 0.5 ms over Low's in all; no visible repeat at 10 m in the maintainer's review | M: 2 PRs |
| **4. Unique textures (megatexture lite)** | chunking and the unique set in `tomori-world`, the ground chart first, 256² a chunk; the server bakes each chunk's macro colour, occlusion, weights and wetness, served by digest through the environment's unique set; the unique array, faded in as it arrives; Low's one read | at most 0.2 ms over stage 3; the farmyard's unique textures at most 15 MB and baked within 2 s, at 256² a chunk; rocks' unique textures through the same path; nothing changed before a bake arrives | L: 3 PRs |
| **5. Physically based, then baked light** | #551's stage 8 over these inputs (`PhysicallyBased` in High, `Stylised` in Low by the reduction), then its stage 10 writing baked light into the same unique coordinates; face charts for steep faces | #551's gates | as #551 |

Stage 1 can start at once. Stage 2 replaces step 3's look; stage 4 is the first that needs the server's baker.

## Risks

- **Variants multiply.** Features combine. The census counts each environment's variants for each tier on CI, with the budgets above, and compiling at load with a persistent cache keeps hitches out of the headset.
- **Seams in unique textures.** Face charts have gutters, and their seams fall on facet edges. The ground chart is continuous within a chunk, with a texel's border to the next. The render tests check a chunk's border at every mip that is sampled.
- **The server bakes before the client draws.** Every tier draws without a bake, so a slow or missing bake is never worse than stage 3.
- **Unique textures at 256² cost memory.** About 12 MB of the Quest's 64 MiB for the farmyard. The budget caps them at 16 MiB, and Low reads only coarse mips.
- **Texture arrays need one size and format each.** The generator makes sets in two size classes. Authored textures that fit neither take bind group 2, one bind each.

## Decisions

The maintainer's answers to the open questions of the first draft:

1. **Texels per chunk: 256².** About 2.7 cm a texel on a 7 m chunk, and 10 to 15 MB of unique textures for the farmyard (about 80 KB a chunk, 147 chunks). Baked light may use the room later.
2. **Rocks: generated texture coordinates are the gold standard.** The generator that makes the rocks unwraps them into a texture coordinate set, with even texel density and seams where facets meet, so a rock carries tiling layers continuously across edges and its own unique baked texture (moss, wear, occlusion) like a terrain chunk, through the material path authored models use. **Per-face projection (`FacePlane`) is the fallback** until the generator unwraps them, and for anything without coordinates. Nearest-axis projection (#569) is no longer the plan for rocks and is not kept as a mode. 3D textures are noted as a later option for cut or broken surfaces on Ultra, not for the Quest (memory, or shader cost if procedural).
3. **Layers are not hard-coded.** A material holds a list of layers of any length. The limit is a budget each tier declares (the Quest's tiers start at four); weights pack four to an RGBA texture, as many textures as needed. A material over a tier's budget drops its faintest layers on that tier (`Material::features(tier)`), and the server warns when the environment loads.
4. **#570 is closed** (done; it pointed at this proposal). #569 is still to be reworked as projection modes; #568 is kept, renamed `tomori-texture-generator`.

## Design changes this would make

As each stage is built:

- `rendering.md` gains the material model, the tier's reduction, the variant key, the bindings and the per-tier budgets, replacing "Faceted surfaces are textured by projection";
- `assets.md` gains vertex attributes and streams, glTF's extensions read, and tangents, and loses model drawing;
- `content.md` gains unique sets and their bakes;
- `farmyard.md` gains its layered ground and each surface's coordinates;
- the rock generator (`tomori-environment-*`) gains its unwrap, documented in `farmyard.md`;
- `crates.md` gains `tomori-texture-generator`, the only new crate, and says model drawing is in `tomori-render`.

Until each is built, this document is a proposal, not a requirement.
