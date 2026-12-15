// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The farmyard submits its models' materials to the render world, each piece painted with its primitive's, its ferns'
//! and plaques' with theirs, and its models are drawn through them exactly as they were uploaded, until the world says
//! otherwise.
use super::culling::{quest_eyes, viewpoints, with_hens};
use super::*;
use tomori_render::materials::{self, Pipeline};

/// Every model the farmyard draws, the hens among them.
fn models(farmyard: &Farmyard) -> Vec<&Drawn> {
    let backdrop = &farmyard.backdrop;
    [
        &farmyard.yard,
        &farmyard.coop,
        &farmyard.campsite,
        &farmyard.beach,
        &farmyard.sticks,
        &farmyard.logs,
        &farmyard.stones,
    ]
    .into_iter()
    .chain([&backdrop.trail, &backdrop.terrace, &backdrop.foothills])
    .chain(&backdrop.plants)
    .chain([&backdrop.stones, &backdrop.rock])
    .chain(&farmyard.chickens)
    .collect()
}

#[test]
fn the_farmyard_s_models_are_drawn_through_the_world_s_materials_as_they_were_uploaded() {
    test_gpu::with(|test_gpu::Gpu { device, queue, .. }| {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let size = (192, 160);
        let mut farmyard = with_hens(&device, &queue, size.0, size.1);
        let (_, eyes, facing) = viewpoints()[0];
        let clips = quest_eyes(eyes, facing);
        let picture =
            |farmyard: &Farmyard| capture_clip(&device, &queue, farmyard, 4, clips[0], size);
        // Before: without a world, against the eyes' frustum, by every lamp, each model's materials as it says them
        // itself, its ground's layers among them.
        farmyard.cull(&queue, &Views::new(&clips));
        let before = picture(&farmyard);
        let repainted: Vec<usize> = models(&farmyard)
            .iter()
            .map(|drawn| drawn.repainted)
            .collect();
        // Through the world, by every lamp too, so that only its materials could change what is drawn.
        let mut world = World::new();
        let root = world.add_root();
        world.set_views(&clips);
        farmyard.set_lamps_listed(false);
        let frame = |farmyard: &mut Farmyard, world: &mut World| {
            farmyard.submit(world, root);
            world.cull();
            farmyard.cull(&queue, &Views::of(world, root));
            picture(farmyard)
        };
        let after = frame(&mut farmyard, &mut world);
        assert_eq!(
            before, after,
            "drawn through the world's materials, it changed"
        );
        // Every piece is painted with a material the model pipeline draws, just as it was drawn without a world: nothing
        // more rewritten.
        let mut pieces = 0;
        for (drawn, repainted) in models(&farmyard).into_iter().zip(repainted) {
            let item = drawn.item.expect("each is submitted");
            assert_eq!(drawn.painted.len(), drawn.materials.len());
            assert_eq!(drawn.repainted, repainted);
            for (instance, material) in drawn.batch.materials(&drawn.model).enumerate() {
                let painted = world.instance_material(item, instance);
                assert_eq!(painted, material.map(|material| &drawn.materials[material]));
                if let Some(painted) = painted {
                    assert_eq!(materials::pipeline(painted), Some(Pipeline::Models));
                    assert!(painted.lamps && painted.hazed);
                }
                pieces += 1;
            }
        }
        assert!(pieces > 300, "{pieces}");
        // The ferns by their own pipeline, lit by their own lamps; the plaques unlit, their text blended.
        let ferns = world
            .instance_material(farmyard.ferns.item.unwrap(), 0)
            .unwrap();
        assert_eq!(materials::pipeline(ferns), Some(Pipeline::Custom(0)));
        assert!(ferns.lamps);
        let plaques = world
            .instance_material(farmyard.plaques.item.unwrap(), 0)
            .unwrap();
        assert_eq!(materials::pipeline(plaques), Some(Pipeline::Surfaces));
        assert_eq!(plaques.alpha, Alpha::Blend);
        // The coop's paint, as the world says it, is drawn so.
        let repainted = farmyard.coop.repainted;
        let paint = farmyard.coop.painted[0];
        let kept = world.material(paint).unwrap().clone();
        *world
            .material_mut(paint)
            .unwrap()
            .layer_mut()
            .unwrap()
            .base_color
            .factor_mut() = glam::Vec4::new(0.0, 0.0, 1.0, 1.0);
        let painted = frame(&mut farmyard, &mut world);
        assert_eq!(farmyard.coop.repainted, repainted + 1);
        assert_ne!(painted, after);
        // What no model draws, it leaves as it was.
        world.material_mut(paint).unwrap().shading = Shading::Own;
        assert_eq!(frame(&mut farmyard, &mut world), painted);
        assert_eq!(farmyard.coop.repainted, repainted + 1);
        // As it was, it is drawn as it was.
        *world.material_mut(paint).unwrap() = kept;
        assert_eq!(frame(&mut farmyard, &mut world), after);
        assert_eq!(farmyard.coop.repainted, repainted + 2);
        assert!(pollster::block_on(scope.pop()).is_none());
    });
}

/// The census of the farmyard's materials, its hens' among them: in each tier, the shader variants they need and the
/// reads a pixel of each costs, within the tier's budget. Set `TOMORI_MATERIAL_CENSUS` to print it.
#[test]
fn the_census_of_the_farmyard_s_materials_keeps_each_tier_s_budget() {
    test_gpu::with(|test_gpu::Gpu { device, queue, .. }| {
        let mut farmyard = with_hens(&device, &queue, 32, 32);
        let mut world = World::new();
        let root = world.add_root();
        farmyard.submit(&mut world, root);
        let census = tomori_render::world::Census::of(world.materials(root));
        if std::env::var_os("TOMORI_MATERIAL_CENSUS").is_some() {
            eprintln!(
                "The farmyard's {} materials:\n{census}",
                world.materials(root).count()
            );
        }
        assert_eq!(census.overruns(), []);
        // Low reads no texture, drawing every model by the same few variants: stylised, opaque or cut out; the ground's
        // layers blended by their means at each vertex; the ferns' own pipeline; the plaques unlit. High and Ultra read
        // the earth's, the stone's, the bark's and the cliffs' base colour and normal map, two reads a pixel, each by its
        // own coordinates, a variant each but the stone's and the bark's, both by their first set; and the ground's two
        // strongest layers, four reads, in High, and all four, eight reads, in Ultra.
        for tier in &census.tiers {
            let textured = tier.tier != Tier::Low;
            assert_eq!(
                tier.most_reads(),
                match tier.tier {
                    Tier::Low => 0,
                    Tier::High => 4,
                    Tier::Ultra => 8,
                },
                "{}",
                tier.tier
            );
            assert!(tier.dropped.iter().all(|dropped| *dropped == 0));
            let by: Vec<_> = tier
                .variants
                .iter()
                .filter(|(variant, _)| variant.maps.base_color && variant.maps.normal)
                .map(|(variant, _)| variant.modes)
                .collect();
            assert_eq!(by.len(), if textured { 4 } else { 0 }, "{}", tier.tier);
            assert_eq!(
                (
                    by.iter().filter(|modes| modes.top_down).count(),
                    by.iter().filter(|modes| modes.face_plane).count(),
                    by.iter().filter(|modes| modes.sets == 1).count(),
                ),
                if textured { (2, 1, 1) } else { (0, 0, 0) }
            );
            // The ground's: four layers, weighed by its vertices, meeting by their heights where they are sampled.
            let ground: Vec<_> = tier
                .variants
                .iter()
                .filter(|(variant, _)| variant.layers == 4)
                .map(|(variant, _)| *variant)
                .collect();
            assert_eq!(ground.len(), 1, "{}", tier.tier);
            assert!(ground[0].weights.vertex);
            assert_eq!(ground[0].height_transition, textured);
            assert_eq!(
                ground[0].sampled,
                match tier.tier {
                    Tier::Low => 0,
                    Tier::High => 2,
                    Tier::Ultra => 4,
                }
            );
            // Its variant in Low is its own, in place of one of the textured ones.
            assert_eq!(
                tier.variants.len(),
                census.tiers[0].variants.len() + by.len() - usize::from(textured),
                "{}",
                tier.tier
            );
        }
        let variants: Vec<_> = census.tiers[0]
            .variants
            .iter()
            .map(|(variant, _)| (variant.shading, variant.alpha))
            .collect();
        for drawn in [
            (Shading::Stylised, Alpha::Opaque),
            (Shading::Custom(0), Alpha::Opaque),
            (Shading::Unlit, Alpha::Blend),
        ] {
            assert!(variants.contains(&drawn), "{drawn:?} in {variants:?}");
        }
        assert!(variants.len() <= 6, "{variants:?}");
    });
}
