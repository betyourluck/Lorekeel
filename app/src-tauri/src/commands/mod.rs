//! Tauri の command を領域ごとに置く層 (frontend からの入口)。正本の操作はここから harness / gm_core へ渡す。

pub(crate) mod build;
pub(crate) mod claims;
pub(crate) mod config;
pub(crate) mod dice;
pub(crate) mod editor;
pub(crate) mod files;
pub(crate) mod game;
pub(crate) mod local_llm;
pub(crate) mod media;
pub(crate) mod packages;
pub(crate) mod party;
pub(crate) mod play;
pub(crate) mod relay;
pub(crate) mod saves;
pub(crate) mod site;
