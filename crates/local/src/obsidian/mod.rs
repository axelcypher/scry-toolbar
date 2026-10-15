//! Obsidian notes: vault discovery, an in-memory index with live updates, and the provider.

mod frontmatter;
mod index;
mod provider;

pub use frontmatter::{Frontmatter, parse_frontmatter};
pub use index::{Note, VaultIndex, detect_vaults, index_vault};
pub use provider::ObsidianProvider;
