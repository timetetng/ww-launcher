//! 库街区（kurobbs）登录、每日数据抓取与本地缓存。

pub mod api;
pub mod battle;
pub mod config;
pub mod derive;
pub mod http;
pub mod icon;
pub mod login;
pub mod model;
pub mod score;
pub mod sync;

#[cfg(test)]
mod tests;
