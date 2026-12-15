//! Beds' `occupied` (`BedBlock.OCCUPIED`): the head of a bed someone sleeps
//! in, which the foot copies (`updateShape`). `LivingEntity.startSleeping`
//! sets it and `stopSleeping` clears it. A villager's come with its mob
//! events (`MobEvent::BedOccupied`); a player's bed is set when it lies
//! down (`try_sleep`) and freed in the level's tick once nobody sleeps in it
//! any more, whichever way they got up: waking, the Leave Bed button, death,
//! a broken bed, or leaving the game.
use super::{Dim, Game};
use super::bed_geometry::{self, FLAT_BED_TOP, SleepOn};
use horizon_client::Result;

impl Game<'_> {
    /// `AbstractBedBlock.getSleepHeight` for the bed whose head is `head`: the
    /// top of the shape of the part the sleeper lies on — the head's own for
    /// an ordinary bed, the foot's for a straw bed's head (`StrawBedBlock`),
    /// and vanilla's flat `BedBlock` top when the pack gives the block no
    /// shape. The sleeper's y is that top plus `0.125` (`setPosToBed`).
    pub(super) fn bed_sleep_height(&self, head: [i32; 3]) -> f64 {
        let facts = self.res.facts();
        let head_state = self.world.block(head[0], head[1], head[2]);
        // `Arc<str>` clones keep the names alive past the borrowed facts, so
        // the shape lookup below can borrow `facts` again.
        let head_name = facts.get(head_state).name.clone();
        let head_props = self.bed_properties(head_state);
        let head_part = head_props.get("part").cloned();
        // The bed faces from the foot to the head, so the foot is one block
        // behind the head along `facing`.
        let foot = (head_part.as_deref() == Some("head")).then(|| {
            let d =
                super::facing_offset(head_props.get("facing").map_or("north", String::as_str));
            [head[0] - d[0], head[1], head[2] - d[2]]
        });
        let foot_state = foot.map(|f| self.world.block(f[0], f[1], f[2]));
        let foot_name = foot_state.map(|s| facts.get(s).name.clone());
        let foot_part = foot_state
            .map(|s| self.bed_properties(s))
            .and_then(|p| p.get("part").cloned());
        let on = bed_geometry::slept_on(
            &head_name,
            head_part.as_deref(),
            foot_name.as_deref().map(|n| (n, foot_part.as_deref())),
        );
        let (pos, state) = match (on, foot, foot_state) {
            (Some(SleepOn::Foot), Some(foot), Some(state)) => (foot, state),
            _ => (head, head_state),
        };
        let f = facts.get(state);
        let offset = if f.outline_offset {
            self.pack
                .context
                .tables
                .offset(state, pos[0], pos[2])
                .unwrap_or([0.0; 3])
        } else {
            [0.0; 3]
        };
        let base_y = f64::from(pos[1]) + offset[1];
        bed_geometry::sleep_height(f.outline.iter().copied(), base_y).unwrap_or(FLAT_BED_TOP)
    }

    /// `BlockState.getValues`, or nothing when the pack does not know the state.
    fn bed_properties(
        &self,
        state: horizon_world::registry::BlockStateId,
    ) -> horizon_world::block_state_properties::BlockProperties {
        self.pack
            .assets
            .registry
            .state(state)
            .map(|s| s.properties.clone())
            .unwrap_or_default()
    }

    /// `setBlockAndUpdate(head, state.setValue(OCCUPIED, occupied))`, when
    /// the block at `head` is still a bed and not already so.
    pub(super) fn set_bed_occupied(&mut self, head: [i32; 3], occupied: bool) {
        let registry = &self.pack.assets.registry;
        let Some(mut state) = registry
            .state(self.world.block(head[0], head[1], head[2]))
            .cloned()
        else {
            return;
        };
        let value = if occupied { "true" } else { "false" };
        if state.properties.get("occupied").is_none_or(|v| v == value) {
            return;
        }
        state.properties.insert("occupied".into(), value.into());
        let Some(id) = registry.id(&state) else {
            return;
        };
        if let Err(e) = self.level_set(head, id) {
            log::warn!("could not mark the bed at {head:?} occupied={value}: {e}");
        }
    }

    /// `LivingEntity.startSleeping` for the player in place (the host, or
    /// a guest during its turn): the bed it lies in is occupied.
    pub(super) fn occupy_bed(&mut self, head: [i32; 3]) {
        self.set_bed_occupied(head, true);
        if !self.player_beds.contains(&(self.dim, head)) {
            self.player_beds.push((self.dim, head));
        }
    }

    /// Whether a player in the level in place still sleeps in `head`.
    fn player_in_bed(&self, head: [i32; 3]) -> bool {
        self.sleeping == Some(head)
            || self.lan.as_ref().is_some_and(|h| {
                h.hub
                    .guests
                    .iter()
                    .any(|g| g.bed == Some(head) && g.dimension == self.dim.id())
            })
    }

    /// `LivingEntity.stopSleeping` for the players who got up: the beds of
    /// this level nobody sleeps in any more are free again. Runs in each
    /// level's tick, after the players' packets and sleep ticks, never inside
    /// a guest's turn (where the hub is taken out of `Game`).
    pub(super) fn free_left_beds(&mut self) {
        let dim = self.dim;
        let left: Vec<[i32; 3]> = self
            .player_beds
            .iter()
            .filter(|(d, head)| *d == dim && !self.player_in_bed(*head))
            .map(|(_, head)| *head)
            .collect();
        for head in left {
            self.player_beds.retain(|b| *b != (dim, head));
            self.set_bed_occupied(head, false);
            // AbstractBedBlock.onStopSleeping: the Overworld's straw_bed_rule
            // has destroy_on_leave, so a straw bed breaks when its sleeper gets up.
            let bed = self.world.block(head[0], head[1], head[2]);
            let straw = &*self.res.facts().get(bed).name == "minecraft:straw_bed";
            if dim == Dim::Overworld
                && straw
                && let Err(e) = self.destroy_straw_bed(head)
            {
                log::warn!("could not break the straw bed at {head:?}: {e}");
            }
        }
    }

    /// The levels with a bed a player marked occupied: they tick until the
    /// bed is freed.
    pub(super) fn player_bed_levels(&self) -> impl Iterator<Item = Dim> + '_ {
        self.player_beds.iter().map(|(d, _)| *d)
    }

    /// `PlayerList.removeAll` before the server's last save: every player
    /// leaves (`ServerPlayer.disconnect` stops its sleep), so no bed is
    /// saved occupied by a player who is not in it when the world opens
    /// again. Each bed is freed in its own level.
    pub(super) fn free_player_beds(&mut self) -> Result<()> {
        if self.player_beds.is_empty() {
            return Ok(());
        }
        let back = self.dim;
        for (dim, head) in std::mem::take(&mut self.player_beds) {
            self.enter_level(None, dim)?;
            // A client holds no other levels (`enter_level`).
            if self.dim == dim {
                self.set_bed_occupied(head, false);
            }
        }
        self.enter_level(None, back)
    }
}
