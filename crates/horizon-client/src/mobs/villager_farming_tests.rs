use super::*;
use std::sync::Arc;

fn put(
    world: &mut crate::world::World,
    x: i32,
    y: i32,
    state: horizon_world::registry::BlockStateId,
) {
    if !world.chunks.contains_key(&(x >> 4, 0)) {
        world
            .chunks
            .insert((x >> 4, 0), Arc::new(crate::chunk::Chunk::empty(x >> 4, 0)));
    }
    world.set(x, y, 0, state).unwrap();
}

#[test]
#[ignore = "tools/test_villager_farming_parity.py supplies the vanilla oracle"]
fn vanilla_farming_classification_matches_the_oracle() {
    let path = std::env::var_os("HORIZON_FARMING_ORACLE").expect("vanilla oracle output");
    let rows: Vec<(u32, Vec<bool>)> = std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|line| {
            let mut fields = line.split_whitespace();
            (
                fields.next().unwrap().parse().unwrap(),
                fields.map(|f| f.parse().unwrap()).collect(),
            )
        })
        .collect();
    assert!(!rows.is_empty());
    assert!(super::super::world::with_built_test_world(
        &[],
        |world, _| {
            for (x, (state, _)) in rows.iter().enumerate() {
                put(
                    world,
                    x as i32,
                    0,
                    horizon_world::registry::BlockStateId(*state),
                );
            }
        },
        |w, _| {
            for (x, (state, expected)) in rows.iter().enumerate() {
                let p = [x as i32, 0, 0];
                assert_eq!(
                    vec![
                        super::super::villager::crop(w, p),
                        super::super::villager::ripe_crop(w, p),
                        farmland_valid(w, [p[0], 1, 0])
                    ],
                    *expected,
                    "state={state}"
                );
            }
        }
    ));
}
