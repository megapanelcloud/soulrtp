//! What the plugin listens to.

mod damage;
mod players;
mod signs;

use soulshale_plugin::{Concurrent, Load, Result};

use crate::SoulRtp;
use crate::menus;

pub fn register(load: &mut Load<SoulRtp, Concurrent>) -> Result<()> {
    players::register(load)?;
    damage::register(load)?;
    signs::register(load)?;
    menus::worlds::register(load)
}
