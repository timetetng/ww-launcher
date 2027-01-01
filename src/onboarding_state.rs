//! 首次启动向导的状态类型。

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OnboardingBranch {
    Existing,
    New,
}

#[derive(Clone, Debug, Default)]
pub struct OnboardingState {
    pub step: u8,
    pub branch: Option<OnboardingBranch>,
    pub picked_dir: Option<String>,
    pub use_picked: bool,
    pub note: String,
    pub error: Option<String>,
}
