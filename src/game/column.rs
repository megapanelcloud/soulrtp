//! The blocks of one column of a loaded chunk, as the safety rules see them.

use soulshale_plugin::{BlockPos, BlockState, Result, WorldMut, raw};

use crate::core::{Core, lock};
use crate::logic::safety::{self, Column, Facts};

pub struct Reader<'a> {
    pub core: &'a Core,
    pub world: WorldMut<'a>,
    pub blacklist: &'a [String],
    pub x: i32,
    pub z: i32,
}

/// Looks up what a block state means, once per state.
fn describe(state: BlockState, pos: BlockPos, blacklist: &[String]) -> Result<Facts> {
    let mut top: Option<f64> = None;
    raw::blocks::state_shape(state.0, pos, &mut |b| {
        top = Some(top.map_or(b.max.y, |t| t.max(b.max.y)));
    })?;
    let text = state.text()?;
    let id = text.split('[').next().unwrap_or_default();
    let waterlogged = text.contains("waterlogged=true");
    Ok(safety::facts(id, top, waterlogged, blacklist))
}

impl Column for Reader<'_> {
    fn at(&mut self, dx: i32, y: i32, dz: i32) -> Option<Facts> {
        let pos = BlockPos {
            x: self.x + dx,
            y,
            z: self.z + dz,
        };
        let state = self.world.block(pos).ok()?;
        if state == BlockState::NONE {
            return None;
        }
        let known = lock(&self.core.blocks).get(&state).copied();
        if known.is_some() {
            return known;
        }
        let facts = describe(state, pos, self.blacklist).ok()?;
        lock(&self.core.blocks).insert(state, facts);
        Some(facts)
    }
}
