//! `DamageSource.getDirectEntity`'s factory rule (`DamageSources`): which
//! damage types pass their projectile as the direct entity, and which pass
//! the causing living entity instead.
//!
//! Every factory that takes one living entity passes it as both the causing
//! and the direct entity — a melee hit, a sting, a sonic boom, thorns. The
//! projectile factories pass the projectile as direct and its shooter as
//! causing. `magic()` and the blasts pass neither a projectile nor a direct
//! entity, even during a projectile's impact.

/// Whether vanilla's factory for `damage_type` passes the projectile as
/// `DamageSource.getDirectEntity` (`arrow`, `trident`, `thrown`, `spit`,
/// `fireball`, `unattributed_fireball`, `wither_skull`, `wind_charge`,
/// `fireworks`, `mob_projectile`, `indirect_magic`). `magic()` does not, and
/// neither does a blast: those stay entity-free even during a projectile's
/// impact.
pub fn names_its_projectile(damage_type: &str) -> bool {
    matches!(
        damage_type,
        "minecraft:arrow"
            | "minecraft:trident"
            | "minecraft:fireball"
            | "minecraft:unattributed_fireball"
            | "minecraft:wither_skull"
            | "minecraft:mob_projectile"
            | "minecraft:thrown"
            | "minecraft:wind_charge"
            | "minecraft:fireworks"
            | "minecraft:spit"
            | "minecraft:indirect_magic"
    )
}

/// Whether the causing entity deals `damage_type` itself, so it is the
/// source's direct entity too (`DamageSources`: these factories pass their
/// single living entity as both cause and direct).
pub fn direct_entity_source(damage_type: &str) -> bool {
    matches!(
        damage_type,
        "minecraft:player_attack"
            | "minecraft:mob_attack"
            | "minecraft:mob_attack_no_aggro"
            | "minecraft:mace_smash"
            | "minecraft:spear"
            | "minecraft:sting"
            | "minecraft:sonic_boom"
            | "minecraft:thorns"
    )
}

/// The factory's direct entity: an explicitly supplied one wins; otherwise
/// the causing entity for a melee type, and the projectile for one that names
/// it. `projectile` is the delivering projectile's id, `causing` the
/// causing entity's; `0` stands for none.
pub fn direct_in(
    explicit: Option<i32>,
    damage_type: &str,
    causing: i32,
    projectile: Option<i32>,
) -> i32 {
    if let Some(direct) = explicit {
        return direct;
    }
    if direct_entity_source(damage_type) {
        causing
    } else if names_its_projectile(damage_type) {
        projectile.unwrap_or(0)
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::{direct_entity_source, direct_in, names_its_projectile};

    /// `DamageSources`: the projectile factories name their projectile, and
    /// `magic()` and the blasts do not — a blast stays entity-free.
    #[test]
    fn the_projectile_factories_name_their_projectile() {
        for id in [
            "minecraft:arrow",
            "minecraft:trident",
            "minecraft:thrown",
            "minecraft:spit",
            "minecraft:fireball",
            "minecraft:unattributed_fireball",
            "minecraft:wither_skull",
            "minecraft:wind_charge",
            "minecraft:fireworks",
            "minecraft:mob_projectile",
            "minecraft:indirect_magic",
        ] {
            assert!(names_its_projectile(id), "{id}");
        }
        for id in [
            "minecraft:magic",
            "minecraft:explosion",
            "minecraft:player_explosion",
            "minecraft:player_attack",
            "minecraft:fall",
        ] {
            assert!(!names_its_projectile(id), "{id}");
        }
    }

    /// The single-entity factories pass that entity as both cause and direct.
    #[test]
    fn the_melee_factories_name_the_causing_entity() {
        for id in [
            "minecraft:player_attack",
            "minecraft:mob_attack",
            "minecraft:mob_attack_no_aggro",
            "minecraft:mace_smash",
            "minecraft:spear",
            "minecraft:sting",
            "minecraft:sonic_boom",
            "minecraft:thorns",
        ] {
            assert!(direct_entity_source(id), "{id}");
        }
        for id in ["minecraft:arrow", "minecraft:magic", "minecraft:explosion"] {
            assert!(!direct_entity_source(id), "{id}");
        }
    }

    /// A supplied direct entity always wins, a melee type falls back to the
    /// causing entity, a projectile type to its projectile, and everything
    /// else has no direct entity.
    #[test]
    fn the_direct_entity_follows_the_factory() {
        assert_eq!(direct_in(Some(7), "minecraft:arrow", 3, Some(9)), 7);
        assert_eq!(direct_in(None, "minecraft:player_attack", 3, Some(9)), 3);
        assert_eq!(direct_in(None, "minecraft:arrow", 3, Some(9)), 9);
        assert_eq!(direct_in(None, "minecraft:arrow", 3, None), 0);
        assert_eq!(direct_in(None, "minecraft:magic", 3, Some(9)), 0);
    }
}
