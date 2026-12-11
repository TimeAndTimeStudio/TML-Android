//! Optional, texture-matched overlays drawn full bright over their base texture in the same
//! terrain fragment: native mods' (`<ns>:emissive/...`). No extra draw calls or world light
//! changes.
use crate::sprites::Sprites;
use std::{collections::BTreeMap, path::Path};

/// Overlay pairs the terrain shader reads (`Globals.emissive_layers`, terrain.wgsl).
pub const MAX: usize = 128;
/// Native mods' own `emissive/` textures, as their API documents.
const NATIVE: usize = 32;

/// Load only bounded, explicitly named emissive textures from the active pack.
pub fn load(root: &Path, sprites: &mut Sprites) {
    let mut names: Vec<_> = crate::atlas_sources::list_textures(root)
        .into_iter()
        .filter(|name| {
            name.split_once(':')
                .is_some_and(|(_, p)| p.starts_with("emissive/"))
        })
        .take(NATIVE)
        .collect();
    names.sort();
    for name in names {
        let file = crate::atlas_sources::texture_path(root, &name, "textures");
        if std::fs::metadata(file).is_ok_and(|m| m.len() <= 1 << 20) {
            let _ = sprites.insert(root, &name);
        }
    }
}

/// The overlay layer's flag (its high bit) for an OptiFine overlay, which draws cutout: opaque
/// where its alpha is at least 0.1 (OptiFine renders SOLID textures' overlays as CUTOUT).
pub const CUTOUT: u32 = 1 << 31;

/// The frame's overlay table: native mods' pairs (at most [`NATIVE`] requested), then the packs'
/// overlay pairs flagged [`CUTOUT`], one per base layer with native mods' first, sorted by
/// base layer for the shader's early exit.
pub fn table<'a>(
    layers: &BTreeMap<String, u32>,
    native: impl IntoIterator<Item = (&'a str, &'a str)>,
    optifine: &'a [(String, String)],
) -> Vec<[u32; 4]> {
    let mut by_base: BTreeMap<u32, [u32; 4]> = BTreeMap::new();
    for pair in mappings(layers, native.into_iter().take(NATIVE)) {
        by_base.insert(pair[0], pair);
    }
    let optifine = optifine.iter().map(|(b, o)| (b.as_str(), o.as_str()));
    for [b, o, z, w] in mappings(layers, optifine) {
        by_base.entry(b).or_insert([b, o | CUTOUT, z, w]);
    }
    by_base.into_values().collect()
}

/// Only loaded base/overlay pairs are sent to the GPU; sorted for vertex lookup.
pub fn mappings<'a>(
    layers: &BTreeMap<String, u32>,
    requests: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Vec<[u32; 4]> {
    let mut pairs = BTreeMap::new();
    for (base, overlay) in requests.into_iter().take(MAX) {
        if let (Some(&b), Some(&o)) = (layers.get(base), layers.get(overlay)) {
            pairs.entry(b).or_insert(o);
        }
    }
    pairs.into_iter().map(|(b, o)| [b, o, 0, 0]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 16x16 image of one colour, `shade` its red (images of different shades never share a
    /// sprite layer).
    fn png(path: &Path, shade: u8) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
        let mut encoder = png::Encoder::new(file, 16, 16);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        let pixels: Vec<u8> = (0..16 * 16).flat_map(|_| [shade, 9, 9, 255]).collect();
        writer.write_image_data(&pixels).unwrap();
    }

    #[test]
    fn the_table_keeps_native_pairs_first_and_flags_optifine_cutout() {
        let layers: BTreeMap<String, u32> =
            [("a", 5), ("a_e", 6), ("b", 2), ("b_e", 3), ("native", 9)]
                .map(|(n, l)| (n.to_owned(), l))
                .into();
        let optifine = [
            ("a".to_owned(), "a_e".to_owned()),
            ("b".to_owned(), "b_e".to_owned()),
        ];
        // A native mod pairs `a` too: its pair wins; `b` stays the pack's, flagged.
        let t = table(&layers, [("a", "native")], &optifine);
        assert_eq!(
            t,
            [[2, 3 | CUTOUT, 0, 0], [5, 9, 0, 0]],
            "sorted by base layer"
        );
        // Native mods keep their 32: of 40 requests on 40 bases, the first 32.
        let layers: BTreeMap<String, u32> =
            (0..41u32).map(|i| (format!("s{i}"), 100 + i)).collect();
        let names: Vec<String> = (1..41).map(|i| format!("s{i}")).collect();
        let many = names.iter().map(|n| (n.as_str(), "s0"));
        let t = table(&layers, many, &[]);
        assert_eq!(t.len(), 32);
        assert_eq!(
            t.last(),
            Some(&[132, 100, 0, 0]),
            "s32 last; s33 to s40 cut"
        );
    }
    #[test]
    fn only_existing_pairs_are_mapped() {
        let layers = [
            ("minecraft:block/ore".into(), 3),
            ("mine:emissive/ore".into(), 7),
        ]
        .into();
        assert_eq!(
            mappings(
                &layers,
                [
                    ("minecraft:block/ore", "mine:emissive/ore"),
                    ("missing", "mine:emissive/ore")
                ]
            ),
            vec![[3, 7, 0, 0]]
        );
    }
}
