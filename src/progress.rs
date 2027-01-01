//! 进度显示所用的纯状态模型。

#[derive(Clone)]
pub struct ProgressView {
    pub kind: Option<String>,
    pub label: String,
    pub completed: f64,
    pub total: Option<f64>,
    pub speed: Option<f64>,
    pub seq: u64,
    pub file: Option<String>,
    pub action: Option<String>,
    pub downloading: Option<bool>,
}

impl ProgressView {
    pub fn indeterminate(label: impl Into<String>) -> Self {
        Self {
            kind: None,
            label: label.into(),
            completed: 0.0,
            total: None,
            speed: None,
            seq: 0,
            file: None,
            action: None,
            downloading: Some(false),
        }
    }

    pub fn determinate(&self) -> bool {
        self.total.is_some_and(|total| total > 0.0)
    }

    pub fn percent(&self) -> f64 {
        match self.total.filter(|total| *total > 0.0) {
            Some(total) => ((self.completed / total) * 100.0).clamp(0.0, 100.0),
            None => 0.0,
        }
    }

    pub fn is_processing(&self) -> bool {
        match self.downloading {
            Some(downloading) => !downloading,
            None => {
                matches!(
                    self.kind.as_deref(),
                    Some("overall" | "stage_overall" | "stage_group")
                ) || (self.kind.is_none() && is_processing_label(&self.label))
            }
        }
    }

    pub fn is_overall(&self) -> bool {
        matches!(
            self.kind.as_deref(),
            Some("download_overall" | "stage_overall" | "overall")
        ) || self.label == "Total Download"
    }

    pub fn is_stage_group(&self) -> bool {
        self.kind.as_deref() == Some("stage_group")
    }
}

pub(crate) fn is_processing_label(label: &str) -> bool {
    let label = label.trim();
    if label.ends_with("...") {
        return true;
    }
    [
        "校验",
        "复核",
        "预检",
        "修复文件",
        "迁移",
        "应用差分",
        "应用增量包",
        "探测目标服差异",
        "预合并补丁",
    ]
    .iter()
    .any(|prefix| label.starts_with(prefix))
        || [
            "Verifying",
            "Re-checking",
            "Rechecking",
            "Pre-check",
            "Pre-checking",
            "Repair files",
            "Repairing",
            "Migrating",
            "Applying",
            "Probing",
            "Processing diff",
            "Pre-merging",
        ]
        .iter()
        .any(|prefix| label.starts_with(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn progress(kind: Option<&str>, label: &str) -> ProgressView {
        ProgressView {
            kind: kind.map(ToString::to_string),
            label: label.to_string(),
            completed: 0.0,
            total: None,
            speed: None,
            seq: 0,
            file: None,
            action: None,
            downloading: None,
        }
    }

    #[test]
    fn verify_progress_is_processing_in_zh_and_en() {
        assert!(progress(None, "校验游戏文件...").is_processing());
        assert!(progress(None, "复核下载文件...").is_processing());
        assert!(progress(None, "Verifying game files...").is_processing());
        assert!(progress(None, "Re-checking downloaded files...").is_processing());
        assert!(progress(None, "Pre-check incremental files...").is_processing());
        assert!(progress(None, "Verifying local files...").is_processing());
    }

    #[test]
    fn download_and_protocol_flags_keep_priority() {
        assert!(!progress(Some("download_overall"), "Total Download").is_processing());
        assert!(!progress(None, "Total Download").is_processing());
        assert!(!progress(None, "fg_common.pak").is_processing());
        let mut flagged = progress(None, "Verifying game files...");
        flagged.downloading = Some(true);
        assert!(!flagged.is_processing());
        let mut processing = progress(None, "fg_common.pak");
        processing.downloading = Some(false);
        assert!(processing.is_processing());
        assert!((progress(None, "x").percent() - 0.0).abs() < 1e-9);
    }
}
