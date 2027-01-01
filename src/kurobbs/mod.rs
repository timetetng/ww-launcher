//! 库街区（kurobbs）登录、每日数据抓取与本地缓存。

pub mod api;
pub mod config;
pub mod http;
pub mod login;
pub mod model;

#[cfg(test)]
mod tests;
