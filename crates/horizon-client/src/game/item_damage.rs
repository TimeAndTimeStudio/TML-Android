//! `ItemStack.canBeHurtBy`: whether a hit from `name` may cost a stack
//! durability. A piece carrying `minecraft:damage_resistant` ignores the
//! damage types its `types` field names, so a fire hit leaves a
//! fire-resistant piece alone — and any other type a data pack names too.
use horizon_items::items::ItemStack;
use horizon_world::nbt::Tag;

/// `ItemStack.canBeHurtBy(damageSource)`: `None` when the damage catalogue
/// does not know `name` (no answer to give), otherwise whether this damage may
/// hurt the stack. A stack with no `damage_resistant` component is hurt by
/// everything.
///
/// `default` is the component's data-pack value, for a stack that carries the
/// type only through the pack's default rather than its own NBT.
pub fn stack_can_be_hurt_by(
    default: Option<&serde_json::Value>,
    catalog: &horizon_world::damage_source::Catalog,
    stack: &ItemStack,
    name: &str,
) -> Option<bool> {
    let damage = catalog.id(name)?;
    // Identifiers are ASCII. Compare UTF-16 patch strings directly, including
    // the implicit minecraft namespace, without allocating a conversion.
    let matches = |units: &[u16]| {
        let tag = units.first() == Some(&(b'#' as u16));
        let units = if tag { &units[1..] } else { units };
        let units = units.strip_prefix(&[b':' as u16]).unwrap_or(units);
        let equal = |candidate: &str| {
            if units.contains(&(b':' as u16)) {
                units.iter().copied().eq(candidate.encode_utf16())
            } else {
                candidate
                    .strip_prefix("minecraft:")
                    .is_some_and(|path| units.iter().copied().eq(path.encode_utf16()))
            }
        };
        if tag {
            catalog
                .tags()
                .any(|id| equal(id) && catalog.in_tag(damage, id))
        } else {
            equal(name)
        }
    };
    if let Some(data) = stack.data() {
        // `-minecraft:damage_resistant` removes the component, so the stack is
        // never resistant and every hit may hurt it.
        if data
            .other
            .iter()
            .any(|(key, _)| key == "!minecraft:damage_resistant")
        {
            return Some(true);
        }
        if let Some((_, component)) = data
            .other
            .iter()
            .find(|(key, _)| key == "minecraft:damage_resistant")
        {
            let types = match component {
                Tag::Compound(fields) => fields
                    .iter()
                    .find(|(key, _)| key.0.iter().copied().eq("types".encode_utf16()))
                    .map(|(_, value)| value),
                _ => None,
            };
            let resistant = match types {
                Some(Tag::String(id)) => matches(&id.0),
                Some(Tag::List(ids)) => ids
                    .iter()
                    .any(|id| matches!(id, Tag::String(id) if matches(&id.0))),
                _ => false,
            };
            return Some(!resistant);
        }
    }
    let types = default.and_then(|component| component.get("types"));
    let matches_json = |id: &str| {
        let (tag, id) = id.strip_prefix('#').map_or((false, id), |id| (true, id));
        let id = id.strip_prefix(':').unwrap_or(id);
        let equal = |candidate: &str| {
            candidate == id
                || (!id.contains(':') && candidate.strip_prefix("minecraft:") == Some(id))
        };
        if tag {
            if id.contains(':') {
                catalog.in_tag(damage, id)
            } else {
                catalog
                    .tags()
                    .any(|id| equal(id) && catalog.in_tag(damage, id))
            }
        } else {
            equal(name)
        }
    };
    let resistant = match types {
        Some(serde_json::Value::String(id)) => matches_json(id),
        Some(serde_json::Value::Array(ids)) => ids
            .iter()
            .filter_map(serde_json::Value::as_str)
            .any(matches_json),
        _ => false,
    };
    Some(!resistant)
}

#[cfg(test)]
mod tests {
    use super::stack_can_be_hurt_by;
    use horizon_items::items::ItemStack;

    fn catalog() -> horizon_world::damage_source::Catalog {
        let v = serde_json::json!({
            "data_version": horizon_world::DATA_VERSION,
            "types": [{
                "id": "minecraft:in_fire",
                "message_id": "inFire",
                "exhaustion": "00000000",
                "scaling": "when_caused_by_living_non_player",
                "effects": "burning",
                "death_message_type": "default",
            }],
        });
        let tags = serde_json::json!({
            "minecraft:is_fire": "{\"values\":[\"minecraft:in_fire\"]}",
        });
        horizon_world::damage_source::Catalog::from_json(&v, &tags).unwrap()
    }

    fn stack() -> ItemStack {
        ItemStack::new("minecraft:diamond_helmet", 1)
    }

    /// An unknown damage type never resolves, so the answer is `None` and the
    /// caller keeps the piece as it is.
    #[test]
    fn an_unknown_damage_type_answers_nothing() {
        let json = serde_json::json!({ "types": ["minecraft:in_fire"] });
        assert_eq!(
            stack_can_be_hurt_by(Some(&json), &catalog(), &stack(), "minecraft:lava"),
            None
        );
    }

    /// A piece with no component is hurt by everything: the default is never
    /// resistant.
    #[test]
    fn a_piece_without_the_component_is_hurt_by_everything() {
        assert_eq!(
            stack_can_be_hurt_by(None, &catalog(), &stack(), "minecraft:in_fire"),
            Some(true)
        );
    }

    /// The data-pack `types` matches by id and by tag, with the namespace
    /// optional, and the answer is inverted: a named type is resisted.
    #[test]
    fn the_pack_component_resists_the_types_it_names() {
        let catalog = catalog();
        let by_id = serde_json::json!({ "types": "minecraft:in_fire" });
        let by_tag = serde_json::json!({ "types": ["#is_fire"] });
        let other = serde_json::json!({ "types": ["minecraft:lava"] });
        for json in [&by_id, &by_tag] {
            assert_eq!(
                stack_can_be_hurt_by(Some(json), &catalog, &stack(), "minecraft:in_fire"),
                Some(false)
            );
        }
        assert_eq!(
            stack_can_be_hurt_by(Some(&other), &catalog, &stack(), "minecraft:in_fire"),
            Some(true)
        );
    }
}
