//! 抽卡记录解析、缓存与统计，自包含模块。
//!
//! 纯逻辑分布在 model/url/api/cache/stats，http 只做单次请求封装。

pub mod api;
pub mod cache;
pub mod http;
pub mod importer;
pub mod model;
pub mod service;
pub mod stats;
pub mod url;

#[cfg(test)]
mod tests;
