//! In the End, a pack's `gbuffers_skybasic` draws the sky the same as in the Overworld. Iris
//! 1.11.7 handed it a flat fog fan while the dragon fight's world fog left out vanilla's sky;
//! the bundled pack's End sky reads `worldDir` per fragment and so needs the full sky, not a
//! wedge, which is why the fan was removed and the End draws the pack's sky whatever the fog
//! does. Original fixture, no pack files.
use super::depth_test::{Gpu, SIZE, VERTEX, fixture_frame};
use super::*;
use crate::hud::HudBatch;
use wgpu::TextureFormat as T;

/// `gbuffers_skybasic` writes (0.2, 0.4, 0.6) into colortex0, and final shows colortex0.
fn files() -> Vec<(String, String)> {
    vec![
        (
            "shaders.properties".into(),
            "blend.gbuffers_skybasic=off\n".into(),
        ),
        (
            "gbuffers_skybasic.vsh".into(),
            "#version 120\nvoid main() {\n    gl_Position = ftransform();\n}\n".into(),
        ),
        (
            "gbuffers_skybasic.fsh".into(),
            "#version 120\n/* DRAWBUFFERS:0 */\n\
             void main() {\n    gl_FragData[0] = vec4(0.2, 0.4, 0.6, 1.0);\n}\n"
                .into(),
        ),
        ("final.vsh".into(), VERTEX.into()),
        (
            "final.fsh".into(),
            "#version 120\nuniform sampler2D colortex0;\nvarying vec2 uv;\n\
             void main() {\n    gl_FragColor = texture2D(colortex0, uv);\n}\n"
                .into(),
        ),
    ]
}

/// The pack's picture of the fixture's frame (16 pixels square, 90° field of view, looking level
/// toward +Z) in the End, the world having left the far plane everywhere.
fn picture(gpu: &Gpu, boss_world_fog: bool) -> Vec<[u8; 4]> {
    let color = gpu.texture(T::Rgba8Unorm);
    let depth = gpu.texture(T::Depth32Float);
    gpu.clear(&color, &depth, 0.0);
    let mut post = gpu.load(
        files(),
        World {
            atlas: None,
            material_maps: None,
            lightmap: color.clone(),
            terrain: None,
            block_ids: &[],
            sprite_rects: &[],
            celestial: None,
            gui_size: SIZE,
            clouds: None,
            weather: false,
            hand: false,
        },
        horizon_shaders::GameInputs {
            sky: Some(super::super::pack_sky::inputs()),
            ..Default::default()
        },
    );
    assert!(post.sky.is_some(), "{:?}", post.notes);
    let hud = HudBatch::new(
        SIZE,
        crate::hud::GuiScale {
            requested: 0,
            unicode: false,
        },
    );
    let mut frame = fixture_frame(&hud);
    frame.title = false;
    frame.end_sky = true;
    frame.boss_world_fog = boss_world_fog;
    frame.detail_distance = 192.0;
    frame.fog = Some(crate::fog::FogData {
        color: [0.2, 0.4, 0.6, 1.0],
        environmental_start: 0.0,
        environmental_end: 96.0,
        render_distance_start: 172.8,
        render_distance_end: 192.0,
        sky_end: 96.0,
        cloud_end: 96.0,
    });
    gpu.render(&mut post, &color, &depth, &frame, &mut |_, _, _, _| {})
}

/// The End draws the pack's sky, with the dragon fight's fog and without it: the whole view is
/// the program's colour (the sky's horizon enclosure covers every ray at the far plane), where
/// the fan used to leave the fog wedge and hid the pack's End sky.
#[test]
fn the_end_draws_the_packs_sky() {
    let _gpu = crate::gfx::test_gpu::lock();
    let Some(gpu) = Gpu::new() else { return };
    for boss_world_fog in [false, true] {
        let pixels = picture(&gpu, boss_world_fog);
        let near = |got: u8, want: u8| got.abs_diff(want) <= 1;
        for (i, p) in pixels.iter().enumerate() {
            assert!(
                near(p[0], 51) && near(p[1], 102) && near(p[2], 153),
                "boss_world_fog {boss_world_fog}, pixel {i}: {p:?}"
            );
        }
    }
}
